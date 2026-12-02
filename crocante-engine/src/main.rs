//main.rs contains imports, App, and engine startup.

use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop}; //EventLoop prepares communication with the operating system; ControlFlow determines whether that loop waits or keeps cycling. use lets us write their short names. ActiveEventLoop provides access to the running event loop from inside those event-handling methods. We’ll use it to create the game window and eventually respond to a close request.
//EventLoop starts and drives event processing; ActiveEventLoop lets our application interact with that loop during callbacks.
use winit::window::{Window, WindowId}; //Makes Winit’s Window type available by its short name. This represents the operating-system window that will eventually display the game. WindowId identifies which window an event belongs to. It identifies the window without containing or owning the window itself.
use winit::application::ApplicationHandler; //A contract describing methods an application provides to receive events. We’ll implement it for App, so Winit can call our code when the application resumes or its window receives input.
use winit::event::WindowEvent; //event is Winit’s module containing event types. For Rosenblatt, these events will let the engine react when the player presses a key, resizes the window, or requests that it close. A Resized event, for example, carries the new dimensions.
use wgpu::util::DeviceExt;

#[derive(Default)] //Asks Rust to generate a default initialization for the structure immediately below it.
struct App { //Defines a structure named App: a container for state that persists between operating-system events.
    window: Option<std::sync::Arc<Window>>, //It lets App and the future rendering surface each keep the same operating-system window alive. Arc::new(window) moves the window created into shared ownership.
    renderer: Option<Renderer>, //renderer gives App one field for the surface, device, and queue together.
}

struct Renderer { //struct Renderer defines a home for the graphics resources Crocante will use across redraws.
    surface: wgpu::Surface<'static>, //surface is where the configured presentation surface will live.
    device: wgpu::Device, //device keeps the GPU connection available after startup.
    queue: wgpu::Queue, //queue keeps the matching submission queue available.
    pipeline: wgpu::RenderPipeline,
    vertex_buffer: wgpu::Buffer,
}

impl ApplicationHandler for App { //This is where we’ll define how Rosenblatt responds to application and window events
    fn resumed(&mut self, event_loop: &ActiveEventLoop) { //This is where we’ll create the game window. resumed is the callback name required by Winit. Once we start event processing, Winit calls it at startup and when the application resumes on platforms supporting that lifecycle. &mut self gives the method an exclusive, mutable borrow of the current App. This lets it update self.window while leaving ownership of the application with its caller.
        //event_loop names the parameter through which Winit supplies access to the running loop. : &ActiveEventLoop specifies that parameter’s type. The & means we borrow access rather than take ownership.
        if self.window.is_none() { //we’ll place window creation inside these braces. Since resumed can be called multiple times, this condition will prevent us from creating another window while the application already holds one.
            let attributes = Window::default_attributes()
                .with_title("Rosenblatt"); //we now have the configuration we’ll pass to the operating system when creating the game window.
            let window = event_loop.create_window(attributes)
                .expect("Failed to create a window"); //this is the call that will create Rosenblatt’s operating-system window when the callback runs.
            let window = std::sync::Arc::new(window); //introduces a new binding window with the same name.
            let instance = wgpu::Instance::default(); //wgpu::Instance is the entry point for selecting a GPU and creating a surface, which lets Crocante present rendered frames in Rosenblatt’s window.
            let surface = instance.create_surface(window.clone())
                .expect("Failed to create rendering surface"); //attaches a wgpu presentation surface to that window. We’ll use this surface to select a GPU that can present frames there.
            let adapter_options = wgpu::RequestAdapterOptions { //wgpu::RequestAdapterOptions { ... } builds the settings for selecting an adapter, which is wgpu’s handle to a graphics device.
                compatible_surface: Some(&surface), //compatible_surface: Some(&surface) requires the selected adapter to be able to present frames in Rosenblatt’s window. &surface borrows the surface created, and Some(...) supplies it as a requirement.
                ..Default::default()
            };
            let adapter = pollster::block_on(instance.request_adapter(&adapter_options)) //instance.request_adapter(&adapter_options) creates a Future that will resolve to an adapter compatible with your surface or an error. The & lends wgpu the settings for the request.
                .expect("Failed to find a compatible GPU adapter.");
            let (device, queue) = pollster::block_on(adapter.request_device(&Default::default())) // Crocante will use the device to create graphics resources and record commands, then use the queue to submit those commands to the GPU. adapter.request_device(...) requests a connection to the selected GPU.
                .expect("Failed to create GPU service.");
            let shader = device.create_shader_module(wgpu::include_wgsl!("triangle.wgsl"));
            let size = window.inner_size(); //We’ll pass size.width and size.height to wgpu so its frame textures match the window’s pixel dimensions.
            let config = surface.get_default_config(&adapter, size.width, size.height) //surface.get_default_config(...) chooses settings for presenting frames, including the pixel format and presentation mode. &adapter tells wgpu which GPU’s capabilities to use.
                .expect("No compatible surface configuration.");  
            surface.configure(&device, &config); //surface.configure(...) prepares the surface to supply frame textures that Crocante can render into and present in Rosenblatt’s window. &device lends wgpu the GPU device that will render those frames. &config supplies the chosen dimensions, pixel format, and presentation mode.
            let color_target = wgpu::ColorTargetState::from(config.format);
            let targets = [Some(color_target)];
            let vertices: [[f32; 5]; 4] = [
                [-0.5, 0.5, 1.0, 0.0, 0.0],
                [0.5, 0.5, 1.0, 1.0, 1.0],
                [-0.5, -0.5, 0.0, 1.0, 0.0],
                [0.5, -0.5, 0.0, 0.0, 1.0]
            ];
            let indices: [u16; 6] = [0, 2, 3, 0, 3, 1];
            let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Triangle vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("Quad indices"),
                contents: bytemuck::cast_slice(&indices),
            })
            let vertex_buffer_layout = wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<[f32; 5]>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &wgpu::vertex_attr_array![0 => Float32x2, 1 => Float32x3],
            };
            let vertex = wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(vertex_buffer_layout)],
            };
            let fragment = wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"), //This tells wgpu which function in the shader module to run for the fragment stage.
                compilation_options: Default::default(),
                targets: &targets,
            };
            let pipeline_descriptor = wgpu::RenderPipelineDescriptor {
                label: Some("Triangle pipeline"),
                layout: None,
                vertex,
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                fragment: Some(fragment),
                multiview_mask: None,
                cache: None,
            };
            let pipeline = device.create_render_pipeline(&pipeline_descriptor);
            self.renderer = Some(Renderer { surface, device, queue, pipeline, vertex_buffer });
            window.request_redraw();
            self.window = Some(window); //window is the local window created in the previous statement. Passing it into Some moves ownership into the application’s field. It does not create or copy another window.
            //App now keeps the window alive after resumed returns. Later event callbacks can access that same window through self.window.
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _: WindowId, event: WindowEvent) { //fn window_event(...) defines the callback Winit calls when a window receives an event, such as a key press, resize, or close request. event_loop: &ActiveEventLoop gives the callback borrowed access to the running loop. We’ll use it to exit when the player clicks the close button.
        if let WindowEvent::CloseRequested = event {
            event_loop.exit() //WindowEvent::CloseRequested is the variant Winit sends when the user requests to close the window, such as by clicking its close button.
        }   
        else if let WindowEvent::Resized(size) = event { //WindowEvent::Resized(size) matches a change in the window’s content area and binds its new dimensions to size. The width and height are in physical pixels.
            if size.width == 0 || size.height == 0 {
                return;
            }
            let Some(renderer) = &self.renderer else { //Some(renderer) gives the resize branch a borrowed renderer. We’ll use its surface and device to apply the new dimensions. If a resize arrives before graphics initialization finishes, else { return; } ends that callback.
                return;
            };
            let mut config = renderer.surface.get_configuration()
                .expect("Rendering surface must be configured.");
            config.width = size.width;
            config.height = size.height;
            renderer.surface.configure(&renderer.device, &config);
            if let Some(window) = &self.window {
                window.request_redraw();
            }
        } 
        
        else if let WindowEvent::Occluded(false) = event {
            if let Some(window) = &self.window  {
                window.request_redraw();
            };
        } else if let WindowEvent::RedrawRequested = event {
            let Some(renderer) = &self.renderer else {
                return;
            };
            let current_texture = renderer.surface.get_current_texture();  
            use wgpu::CurrentSurfaceTexture::{Suboptimal, Success};
            let (Success(frame) | Suboptimal(frame)) = current_texture else {
                return;
            };
            let view = frame.texture.create_view(&Default::default()); //gives the render pass access to the frame’s texture.
            let mut encoder = renderer.device.create_command_encoder(&Default::default()); //creates an encoder that records GPU commands for this frame.
            let load = wgpu::LoadOp::Clear(wgpu::Color::BLUE);
            let store = wgpu::StoreOp::Store;
            let ops = wgpu::Operations { load, store };
            let color_attachment = wgpu::RenderPassColorAttachment {
                view: &view, //selects the acquired frame’s texture view as the color target.
                depth_slice: None, //leaves the 3D texture slice selector empty because the frame texture is 2D.
                resolve_target: None,
                ops,
            };
            let color_attachments = [Some(color_attachment)];
            let pass_descriptor = wgpu::RenderPassDescriptor {
                color_attachments: &color_attachments,
                ..Default::default()
            };
           let mut pass = encoder.begin_render_pass(&pass_descriptor);
            pass.set_pipeline(&renderer.pipeline);
            pass.set_vertex_buffer(0, renderer.vertex_buffer.slice(..));
            pass.draw(0..3, 0..1);
            drop(pass);
            renderer.queue.submit([encoder.finish()]); //encoder.finish() turns that work into a command buffer. The brackets make it a one-element array, and queue.submit(...) sends it to the GPU for execution.
            renderer.queue.present(frame); //renderer.queue.present(frame) takes ownership of the acquired SurfaceTexture and schedules it for display after the submitted clear. That’s the step that makes the blue pixels visible in Rosenblatt’s window.
        }
    }
}

fn main() {
    let event_loop = EventLoop::new().expect("Failed to create event loop."); //Creates the event-loop context and stores it in event_loop. This initializes the platform machinery needed to create windows and eventually receive events. Creation can fail; expect(...) stops startup with that message if it does.
    event_loop.set_control_flow(ControlFlow::Wait); //Wait for an event when idle.
    let mut app = App::default();
    event_loop.run_app(&mut app)
        .expect("Failed to run event loop.")
}