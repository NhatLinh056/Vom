//! Draws egui through Direct3D 11 and hands the picture to Windows' compositor directly. The OpenGL way
//! copies through the graphics driver, which on some machines holds a frame back for up to a second.
use egui::{epaint::{image::ImageData, ImageDelta, Primitive, Vertex}, ClippedPrimitive, TextureFilter, TextureId, TexturesDelta};
use std::{collections::HashMap, ffi::c_void};
use windows::{
    core::{s, w, Interface, PCSTR},
    Win32::{
        Foundation::{FreeLibrary, HMODULE, HWND, RECT},
        Graphics::{
            Direct3D::{ID3DBlob, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, D3D_DRIVER_TYPE_HARDWARE, D3D_FEATURE_LEVEL_10_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_11_0},
            Direct3D11::*,
            DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual},
            Dxgi::{Common::*, *},
        },
        System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32},
    },
};

type Res<T> = windows::core::Result<T>;

const SHADER: &str = "
cbuffer Screen : register(b0) { float2 size; float2 unused; };
Texture2D sheet : register(t0);
SamplerState look : register(s0);
struct Point { float4 at : SV_Position; float4 color : COLOR; float2 uv : TEXCOORD; };
Point vs(float2 at : POSITION, float2 uv : TEXCOORD, float4 color : COLOR) {
    Point o;
    o.at = float4(2.0 * at.x / size.x - 1.0, 1.0 - 2.0 * at.y / size.y, 0.0, 1.0);
    o.color = color;
    o.uv = uv;
    return o;
}
float4 ps(Point i) : SV_Target {
    float4 c = i.color * sheet.Sample(look, i.uv);
    // A little noise, less than one step of colour, hides the bands in soft glows.
    float n = frac(52.9829189 * frac(0.06711056 * i.at.x + 0.00583715 * i.at.y));
    c.rgb += (n - 0.5) * 0.95 / 255.0;
    return c;
}";

/// The shaders made ready for the card. Making them pulls in the whole compiler, so what it gives is kept
/// in a file: later starts are quicker and lighter. `anew` leaves the file out of it.
fn shaders(anew: bool) -> Option<(Vec<u8>, Vec<u8>)> {
    use sha2::{Digest, Sha256};
    let name: String = Sha256::digest(SHADER).iter().take(6).map(|b| format!("{b:02x}")).collect();
    let file = crate::store::dir().join(format!("shader-{name}.bin"));
    let read = || {
        let all = std::fs::read(&file).ok()?;
        // Length of the first, the two, and a sum over both.
        let n = u32::from_le_bytes(all.get(..4)?.try_into().ok()?) as usize;
        let (body, sum) = (all.get(4..all.len().checked_sub(32)?)?, &all[all.len() - 32..]);
        (Sha256::digest(body)[..] == *sum && n < body.len()).then(|| (body[..n].to_vec(), body[n..].to_vec()))
    };
    if let Some(both) = Some(()).filter(|_| !anew).and_then(|_| read()) {
        return Some(both);
    }
    let both = compile()?;
    let body = [&both.0[..], &both.1[..]].concat();
    let all = [&(both.0.len() as u32).to_le_bytes()[..], &body, &Sha256::digest(&body)[..]].concat();
    let _ = std::fs::create_dir_all(crate::store::dir());
    let _ = std::fs::write(&file, all);
    Some(both)
}

/// The compiler comes with Windows and is let go again right after.
fn compile() -> Option<(Vec<u8>, Vec<u8>)> {
    type Compile = unsafe extern "system" fn(*const c_void, usize, PCSTR, *const c_void, *const c_void, PCSTR, PCSTR, u32, u32, *mut *mut c_void, *mut *mut c_void) -> i32;
    unsafe {
        let dll = LoadLibraryExW(w!("d3dcompiler_47.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
        let f: Option<Compile> = GetProcAddress(dll, s!("D3DCompile")).map(|f| std::mem::transmute(f));
        let one = |entry: PCSTR, target: PCSTR| {
            let (mut code, mut err) = (std::ptr::null_mut(), std::ptr::null_mut());
            let ok = f?(SHADER.as_ptr() as _, SHADER.len(), PCSTR::null(), std::ptr::null(), std::ptr::null(), entry, target, 1 << 15, 0, &mut code, &mut err);
            if !err.is_null() {
                drop(ID3DBlob::from_raw(err));
            }
            if ok < 0 || code.is_null() {
                return None;
            }
            let b = ID3DBlob::from_raw(code);
            Some(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
        };
        let both = one(s!("vs"), s!("vs_4_0")).zip(one(s!("ps"), s!("ps_4_0")));
        let _ = FreeLibrary(dll);
        both
    }
}

/// The graphics card, before there is a window to draw in.
pub struct Card {
    dev: ID3D11Device,
    cx: ID3D11DeviceContext,
    comp: Option<IDCompositionDevice>,
    code: (Vec<u8>, Vec<u8>),
}

impl Card {
    /// `plain` draws into an ordinary window instead of through the compositor; only for testing in Wine.
    pub fn new(plain: bool) -> Option<Self> {
        unsafe {
            let (mut dev, mut cx) = (None, None);
            // Without the driver's own helper threads: there is too little to draw to be worth their memory.
            let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
            let levels = [D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_10_1, D3D_FEATURE_LEVEL_10_0];
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_HARDWARE, HMODULE::default(), flags, Some(&levels), D3D11_SDK_VERSION, Some(&mut dev), None, Some(&mut cx)).ok()?;
            let dev: ID3D11Device = dev?;
            let comp = if plain { None } else { Some(DCompositionCreateDevice(&dev.cast::<IDXGIDevice>().ok()?).ok()?) };
            let code = shaders(false)?;
            let fits = |code: &(Vec<u8>, Vec<u8>)| {
                let (mut v, mut p) = (None, None);
                dev.CreateVertexShader(&code.0, None, Some(&mut v)).and(dev.CreatePixelShader(&code.1, None, Some(&mut p))).is_ok()
            };
            let code = if fits(&code) { code } else { shaders(true).filter(fits)? };
            Some(Self { cx: cx?, dev, comp, code })
        }
    }

    pub fn name(&self) -> String {
        let find = || unsafe {
            let d = self.dev.cast::<IDXGIDevice>()?.GetAdapter()?.GetDesc()?;
            Res::Ok(String::from_utf16_lossy(d.Description.split(|c| *c == 0).next().unwrap_or(&[])))
        };
        format!("d3d11 {} composed {}\n", find().unwrap_or_default(), self.comp.is_some())
    }

    /// Gives back what the driver keeps ready for the next frame.
    pub fn rest(&self) {
        if let Ok(d) = self.dev.cast::<IDXGIDevice3>() {
            unsafe {
                self.cx.ClearState();
                d.Trim();
            }
        }
    }
}

struct Sheet {
    tex: ID3D11Texture2D,
    view: ID3D11ShaderResourceView,
    look: ID3D11SamplerState,
    size: [usize; 2],
    mips: bool,
}

/// A buffer rewritten every frame, grown when it gets too small.
struct Heap {
    buf: Option<ID3D11Buffer>,
    room: usize,
    kind: D3D11_BIND_FLAG,
}

impl Heap {
    fn new(kind: D3D11_BIND_FLAG) -> Self {
        Self { buf: None, room: 0, kind }
    }

    fn fill<T: Copy>(&mut self, card: &Card, parts: impl Iterator<Item = impl AsRef<[T]>>, total: usize) -> Res<ID3D11Buffer> {
        unsafe {
            let need = total * size_of::<T>();
            if self.buf.is_none() || need > self.room {
                // Room for an open notch from the start: making a bigger one just as it opens would cost a frame.
                self.room = need.next_power_of_two().max(if self.kind == D3D11_BIND_CONSTANT_BUFFER { 256 } else { 1 << 18 });
                let d = D3D11_BUFFER_DESC { ByteWidth: self.room as u32, Usage: D3D11_USAGE_DYNAMIC, BindFlags: self.kind.0 as u32, CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32, ..Default::default() };
                self.buf = None;
                card.dev.CreateBuffer(&d, None, Some(&mut self.buf))?;
            }
            let buf = self.buf.clone().ok_or(windows::core::Error::empty())?;
            let mut m = D3D11_MAPPED_SUBRESOURCE::default();
            card.cx.Map(&buf, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut m))?;
            let mut to = m.pData as *mut T;
            let mut left = total;
            for p in parts {
                let p = p.as_ref();
                let n = p.len().min(left);
                std::ptr::copy_nonoverlapping(p.as_ptr(), to, n);
                to = to.add(n);
                left -= n;
            }
            card.cx.Unmap(&buf, 0);
            Ok(buf)
        }
    }
}

/// The notch's window as the card sees it.
pub struct Surface {
    pub card: Card,
    chain: IDXGISwapChain1,
    /// Kept because the picture is shown only as long as they live.
    _shown: Option<(IDCompositionTarget, IDCompositionVisual)>,
    target: Option<ID3D11RenderTargetView>,
    size: [u32; 2],
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    layout: ID3D11InputLayout,
    blend: ID3D11BlendState,
    raster: ID3D11RasterizerState,
    points: Heap,
    order: Heap,
    screen: Heap,
    sheets: HashMap<TextureId, Sheet>,
}

fn made<T>(x: Option<T>) -> Res<T> {
    x.ok_or(windows::core::Error::empty())
}

impl Surface {
    pub fn new(card: Card, hwnd: HWND, size: [u32; 2]) -> Res<Self> {
        unsafe {
            let dxgi: IDXGIDevice1 = card.dev.cast()?;
            let _ = dxgi.SetMaximumFrameLatency(1);
            let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
            let size = size.map(|x| x.max(1));
            let d = DXGI_SWAP_CHAIN_DESC1 {
                Width: size[0],
                Height: size[1],
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_DISCARD,
                AlphaMode: if card.comp.is_some() { DXGI_ALPHA_MODE_PREMULTIPLIED } else { DXGI_ALPHA_MODE_UNSPECIFIED },
                ..Default::default()
            };
            let (chain, shown) = match &card.comp {
                Some(c) => {
                    let chain = factory.CreateSwapChainForComposition(&card.dev, &d, None)?;
                    let (target, visual) = (c.CreateTargetForHwnd(hwnd, true)?, c.CreateVisual()?);
                    visual.SetContent(&chain)?;
                    target.SetRoot(&visual)?;
                    c.Commit()?;
                    (chain, Some((target, visual)))
                }
                None => (factory.CreateSwapChainForHwnd(&card.dev, hwnd, &d, None, None)?, None),
            };
            let (mut vs, mut ps, mut layout, mut blend, mut raster) = (None, None, None, None, None);
            card.dev.CreateVertexShader(&card.code.0, None, Some(&mut vs))?;
            card.dev.CreatePixelShader(&card.code.1, None, Some(&mut ps))?;
            let part = |name: PCSTR, format, at: usize| D3D11_INPUT_ELEMENT_DESC { SemanticName: name, SemanticIndex: 0, Format: format, InputSlot: 0, AlignedByteOffset: at as u32, InputSlotClass: D3D11_INPUT_PER_VERTEX_DATA, InstanceDataStepRate: 0 };
            let parts = [
                part(s!("POSITION"), DXGI_FORMAT_R32G32_FLOAT, std::mem::offset_of!(Vertex, pos)),
                part(s!("TEXCOORD"), DXGI_FORMAT_R32G32_FLOAT, std::mem::offset_of!(Vertex, uv)),
                part(s!("COLOR"), DXGI_FORMAT_R8G8B8A8_UNORM, std::mem::offset_of!(Vertex, color)),
            ];
            card.dev.CreateInputLayout(&parts, &card.code.0, Some(&mut layout))?;
            let mut b = D3D11_BLEND_DESC::default();
            b.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            card.dev.CreateBlendState(&b, Some(&mut blend))?;
            let r = D3D11_RASTERIZER_DESC { FillMode: D3D11_FILL_SOLID, CullMode: D3D11_CULL_NONE, ScissorEnable: true.into(), DepthClipEnable: true.into(), ..Default::default() };
            card.dev.CreateRasterizerState(&r, Some(&mut raster))?;
            Ok(Self {
                chain,
                _shown: shown,
                target: None,
                size,
                vs: made(vs)?,
                ps: made(ps)?,
                layout: made(layout)?,
                blend: made(blend)?,
                raster: made(raster)?,
                points: Heap::new(D3D11_BIND_VERTEX_BUFFER),
                order: Heap::new(D3D11_BIND_INDEX_BUFFER),
                screen: Heap::new(D3D11_BIND_CONSTANT_BUFFER),
                sheets: HashMap::new(),
                card,
            })
        }
    }

    pub fn load(&mut self, id: TextureId, delta: &ImageDelta) -> Res<()> {
        let letters: Vec<egui::Color32>;
        let px: &[egui::Color32] = match &delta.image {
            ImageData::Color(c) => &c.pixels,
            ImageData::Font(f) => {
                letters = f.srgba_pixels(None).collect();
                &letters
            }
        };
        let [w, h] = delta.image.size();
        if w == 0 || h == 0 {
            return Ok(());
        }
        let row = (w * 4) as u32;
        unsafe {
            if let Some([x, y]) = delta.pos {
                let Some(s) = self.sheets.get(&id) else { return Ok(()) };
                if x + w <= s.size[0] && y + h <= s.size[1] {
                    let area = D3D11_BOX { left: x as u32, top: y as u32, front: 0, right: (x + w) as u32, bottom: (y + h) as u32, back: 1 };
                    self.card.cx.UpdateSubresource(&s.tex, 0, Some(&area), px.as_ptr() as _, row, 0);
                    if s.mips {
                        self.card.cx.GenerateMips(&s.view);
                    }
                }
                return Ok(());
            }
            let mips = delta.options.mipmap_mode.is_some();
            let mut d = D3D11_TEXTURE2D_DESC {
                Width: w as u32,
                Height: h as u32,
                MipLevels: if mips { 0 } else { 1 },
                ArraySize: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32,
                ..Default::default()
            };
            if mips {
                d.BindFlags |= D3D11_BIND_RENDER_TARGET.0 as u32;
                d.MiscFlags = D3D11_RESOURCE_MISC_GENERATE_MIPS.0 as u32;
            }
            let (mut tex, mut view, mut look) = (None, None, None);
            self.card.dev.CreateTexture2D(&d, None, Some(&mut tex))?;
            let tex = made(tex)?;
            self.card.cx.UpdateSubresource(&tex, 0, None, px.as_ptr() as _, row, 0);
            self.card.dev.CreateShaderResourceView(&tex, None, Some(&mut view))?;
            let view = made(view)?;
            if mips {
                self.card.cx.GenerateMips(&view);
            }
            let filter = if delta.options.magnification == TextureFilter::Nearest { D3D11_FILTER_MIN_MAG_MIP_POINT } else { D3D11_FILTER_MIN_MAG_MIP_LINEAR };
            let s = D3D11_SAMPLER_DESC { Filter: filter, AddressU: D3D11_TEXTURE_ADDRESS_CLAMP, AddressV: D3D11_TEXTURE_ADDRESS_CLAMP, AddressW: D3D11_TEXTURE_ADDRESS_CLAMP, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, MaxAnisotropy: 1, ..Default::default() };
            self.card.dev.CreateSamplerState(&s, Some(&mut look))?;
            self.sheets.insert(id, Sheet { tex, view, look: made(look)?, size: [w, h], mips });
        }
        Ok(())
    }

    /// Draws one frame and hands it over without waiting. An error means the card is gone and has to be set up anew.
    pub fn draw(&mut self, size: [u32; 2], ppp: f32, shapes: &[ClippedPrimitive], textures: &TexturesDelta) -> Res<()> {
        for (id, delta) in &textures.set {
            self.load(*id, delta)?;
        }
        unsafe {
            let size = size.map(|x| x.max(1));
            if size != self.size {
                self.target = None;
                self.card.cx.ClearState();
                self.chain.ResizeBuffers(0, size[0], size[1], DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                self.size = size;
            }
            if self.target.is_none() {
                let back: ID3D11Texture2D = self.chain.GetBuffer(0)?;
                self.card.dev.CreateRenderTargetView(&back, None, Some(&mut self.target))?;
            }
            let meshes = || shapes.iter().filter_map(|c| if let Primitive::Mesh(m) = &c.primitive { Some((c.clip_rect, m)) } else { None });
            let (n, k) = meshes().fold((0, 0), |a, (_, m)| (a.0 + m.vertices.len(), a.1 + m.indices.len()));
            let points = self.points.fill::<Vertex>(&self.card, meshes().map(|m| &m.1.vertices), n)?;
            let order = self.order.fill::<u32>(&self.card, meshes().map(|m| &m.1.indices), k)?;
            let wide = [size[0] as f32 / ppp, size[1] as f32 / ppp, 0.0, 0.0];
            let screen = self.screen.fill::<f32>(&self.card, std::iter::once(wide), 4)?;

            let cx = &self.card.cx;
            // Presenting lets go of the target, so everything is set again each time.
            cx.OMSetRenderTargets(Some(&[self.target.clone()]), None);
            if let Some(t) = &self.target {
                cx.ClearRenderTargetView(t, &[0.0; 4]);
            }
            cx.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: size[0] as f32, Height: size[1] as f32, MinDepth: 0.0, MaxDepth: 1.0 }]));
            cx.RSSetState(&self.raster);
            cx.OMSetBlendState(&self.blend, None, u32::MAX);
            cx.IASetInputLayout(&self.layout);
            cx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            cx.IASetVertexBuffers(0, 1, Some(&Some(points)), Some(&(size_of::<Vertex>() as u32)), Some(&0));
            cx.IASetIndexBuffer(&order, DXGI_FORMAT_R32_UINT, 0);
            cx.VSSetShader(&self.vs, None);
            cx.VSSetConstantBuffers(0, Some(&[Some(screen)]));
            cx.PSSetShader(&self.ps, None);
            let (mut v, mut i) = (0, 0);
            let mut on = None;
            for (clip, m) in meshes() {
                let r = RECT {
                    left: ((clip.min.x * ppp).round() as i32).clamp(0, size[0] as i32),
                    top: ((clip.min.y * ppp).round() as i32).clamp(0, size[1] as i32),
                    right: ((clip.max.x * ppp).round() as i32).clamp(0, size[0] as i32),
                    bottom: ((clip.max.y * ppp).round() as i32).clamp(0, size[1] as i32),
                };
                if r.right > r.left && r.bottom > r.top {
                    if let Some(s) = self.sheets.get(&m.texture_id) {
                        if on != Some(m.texture_id) {
                            cx.PSSetShaderResources(0, Some(&[Some(s.view.clone())]));
                            cx.PSSetSamplers(0, Some(&[Some(s.look.clone())]));
                            on = Some(m.texture_id);
                        }
                        cx.RSSetScissorRects(Some(&[r]));
                        cx.DrawIndexed(m.indices.len() as u32, i, v);
                    }
                }
                v += m.vertices.len() as i32;
                i += m.indices.len() as u32;
            }
            self.chain.Present(0, DXGI_PRESENT(0)).ok()?;
        }
        for id in &textures.free {
            self.sheets.remove(id);
        }
        Ok(())
    }
}
