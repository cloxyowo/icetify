//! Direct3D 12 underneath Skia. Without a usable graphics card Windows draws on the processor instead.
use skia_safe::{gpu::{self, d3d::BackendContext, DirectContext, Protected, SurfaceOrigin}, AlphaType, Canvas, ColorType, ImageInfo, Surface};
use std::time::Duration;
use windows::{core::{Interface, Result}, Win32::{Foundation::{CloseHandle, HANDLE, HWND}, System::Threading::WaitForSingleObjectEx, Graphics::{Direct3D::D3D_FEATURE_LEVEL_11_0,
    Direct3D12::*, Dxgi::{Common::*, *}}}};

/// `scene` is the finished picture, `mixed` the same with the parts that move on top of it.
/// Skia never draws into the window's own pages: AMD's driver then keeps a whole processor core busy. The pictures are copied there.
pub struct Screen { pub scene: Surface, mixed: Option<Surface>, pub gpu: DirectContext, chain: IDXGISwapChain3, ready: HANDLE, cleaned: std::time::Instant, courier: Courier, pub amd: bool }

/// Copies pictures to the window.
struct Courier { queue: ID3D12CommandQueue, room: [ID3D12CommandAllocator; 2], list: ID3D12GraphicsCommandList, fence: ID3D12Fence, sent: u64 }
impl Courier {
    unsafe fn new(device: &ID3D12Device, queue: ID3D12CommandQueue) -> Result<Courier> {
        let room = [device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?, device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)?];
        let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &room[0], None)?;
        list.Close()?;
        Ok(Courier { queue, room, list, fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE)?, sent: 0 })
    }
    /// Waits until the graphics card is done with everything but the last `left` copies.
    unsafe fn finish(&self, left: u64) -> Result<()> {
        let goal = self.sent.saturating_sub(left);
        if self.fence.GetCompletedValue() < goal { self.fence.SetEventOnCompletion(goal, HANDLE::default())? } // without an event this waits
        Ok(())
    }
    unsafe fn copy(&mut self, from: &ID3D12Resource, state: D3D12_RESOURCE_STATES, to: &ID3D12Resource) -> Result<()> {
        self.finish(1)?;
        let room = &self.room[self.sent as usize % 2];
        room.Reset()?;
        self.list.Reset(room, None)?;
        // The descriptions borrow the pictures without counting them, so nothing has to be released
        let change = |r: &ID3D12Resource, a, b| D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE, Anonymous: D3D12_RESOURCE_BARRIER_0 {
            Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: std::mem::transmute_copy(r), Subresource: 0, StateBefore: a, StateAfter: b }) } };
        let place = |r: &ID3D12Resource| D3D12_TEXTURE_COPY_LOCATION { pResource: std::mem::transmute_copy(r), Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX, Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 } };
        self.list.ResourceBarrier(&[change(from, state, D3D12_RESOURCE_STATE_COPY_SOURCE), change(to, D3D12_RESOURCE_STATE_PRESENT, D3D12_RESOURCE_STATE_COPY_DEST)]);
        self.list.CopyTextureRegion(&place(to), 0, 0, 0, &place(from), None);
        self.list.ResourceBarrier(&[change(from, D3D12_RESOURCE_STATE_COPY_SOURCE, state), change(to, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_PRESENT)]);
        self.list.Close()?;
        self.queue.ExecuteCommandLists(&[Some(self.list.cast()?)]);
        self.sent += 1;
        self.queue.Signal(&self.fence, self.sent)
    }
}

fn device(factory: &IDXGIFactory4) -> Result<(IDXGIAdapter1, ID3D12Device)> {
    let create = |a: &IDXGIAdapter1| { let mut d = None; unsafe { D3D12CreateDevice(a, D3D_FEATURE_LEVEL_11_0, &mut d) }.ok().and(d) };
    for i in 0.. {
        let Ok(a) = (unsafe { factory.EnumAdapters1(i) }) else { break };
        if unsafe { a.GetDesc1() }?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 { continue }
        if let Some(d) = create(&a) { return Ok((a, d)) }
    }
    let a: IDXGIAdapter1 = unsafe { factory.EnumWarpAdapter() }?;
    create(&a).map(|d| (a, d)).ok_or_else(|| DXGI_ERROR_UNSUPPORTED.into())
}
fn missing() -> windows::core::Error { DXGI_ERROR_UNSUPPORTED.into() }
const FLAGS: DXGI_SWAP_CHAIN_FLAG = DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;

impl Screen {
    pub fn new(window: isize, size: (u32, u32)) -> Result<Screen> {
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
            let (adapter, device) = device(&factory)?;
            let queue: ID3D12CommandQueue = device.CreateCommandQueue(&Default::default())?;
            let look = DXGI_SWAP_CHAIN_DESC1 { Width: size.0.max(1), Height: size.1.max(1), Format: DXGI_FORMAT_R8G8B8A8_UNORM, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Scaling: DXGI_SCALING_NONE, Flags: FLAGS.0 as u32, ..Default::default() };
            let window = HWND(window as _);
            let chain: IDXGISwapChain3 = factory.CreateSwapChainForHwnd(&queue, window, &look, None, None)?.cast()?;
            factory.MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER)?;
            chain.SetMaximumFrameLatency(1)?;
            let ready = chain.GetFrameLatencyWaitableObject();
            let amd = adapter.GetDesc1()?.VendorId == 0x1002;
            let courier = Courier::new(&device, queue.clone())?;
            let mut options = gpu::ContextOptions::new();
            options.reduced_shader_variations = true; // drivers go on improving every shader in the background for seconds
            let mut gpu = gpu::direct_contexts::make_d3d(&BackendContext { adapter, device, queue, memory_allocator: None, protected_context: Protected::No }, &options).ok_or_else(missing)?;
            gpu.set_resource_cache_limit(48 << 20);
            let scene = Self::paper(&mut gpu, size)?;
            Ok(Screen { scene, mixed: None, gpu, chain, ready, cleaned: std::time::Instant::now(), courier, amd })
        }
    }
    fn paper(gpu: &mut DirectContext, size: (u32, u32)) -> Result<Surface> {
        let info = ImageInfo::new((size.0.max(1) as i32, size.1.max(1) as i32), ColorType::RGBA8888, AlphaType::Premul, None);
        gpu::surfaces::render_target(gpu, gpu::Budgeted::No, &info, None, SurfaceOrigin::TopLeft, None, false, None).ok_or_else(missing)
    }
    pub fn resize(&mut self, size: (u32, u32)) -> Result<()> {
        // Windows wants every page back before it changes their size
        self.mixed = None;
        let _ = self.gpu.flush_submit_and_sync_cpu();
        unsafe { self.courier.finish(0) }?;
        self.gpu.free_gpu_resources();
        unsafe { self.chain.ResizeBuffers(2, size.0.max(1), size.1.max(1), DXGI_FORMAT_UNKNOWN, FLAGS) }?;
        self.scene = Self::paper(&mut self.gpu, size)?;
        Ok(())
    }
    /// Waits until the last picture is on its way, so what is drawn next is as fresh as possible.
    pub fn wait(&self) { unsafe { WaitForSingleObjectEx(self.ready, 100, false); } }
    /// Puts the scene on the screen, with `over` on top of it if there is something.
    pub fn show(&mut self, over: Option<impl FnOnce(&Canvas)>) -> Result<()> {
        let mixing = over.is_some();
        if let Some(over) = over {
            let size = (self.scene.width() as u32, self.scene.height() as u32);
            let mut mixed = match self.mixed.take() { Some(m) => m, None => Self::paper(&mut self.gpu, size)? };
            let picture = self.scene.image_snapshot();
            let c = mixed.canvas();
            c.reset_matrix();
            let mut p = skia_safe::Paint::default();
            p.set_blend_mode(skia_safe::BlendMode::Src);
            c.draw_image(&picture, (0, 0), Some(&p));
            let n = c.save();
            over(c);
            c.restore_to_count(n);
            self.mixed = Some(mixed);
        }
        if self.gpu.flush_and_submit().is_err() { return Err(missing()) }
        let picture = self.mixed.as_mut().filter(|_| mixing).unwrap_or(&mut self.scene);
        let texture = gpu::surfaces::get_backend_texture(picture, skia_safe::surface::BackendHandleAccess::FlushRead).ok_or_else(missing)?;
        let info = texture.d3d_texture_resource_info().ok_or_else(missing)?;
        unsafe {
            let page: ID3D12Resource = self.chain.GetBuffer(self.chain.GetCurrentBackBufferIndex())?;
            self.courier.copy(&info.resource, info.resource_state, &page)?;
        }
        unsafe { self.chain.Present(1, DXGI_PRESENT(0)) }.ok()?;
        if self.cleaned.elapsed() > Duration::from_secs(2) {
            // Animations need room that nothing uses afterwards
            self.gpu.perform_deferred_cleanup(Duration::from_secs(3), None);
            self.cleaned = std::time::Instant::now();
        }
        Ok(())
    }
}
impl Drop for Screen {
    fn drop(&mut self) {
        let _ = self.gpu.flush_submit_and_sync_cpu();
        unsafe { let _ = self.courier.finish(0); let _ = CloseHandle(self.ready); }
    }
}
