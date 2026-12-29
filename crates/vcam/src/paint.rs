//! Changes colors, sharpness and position on the graphics card: two small drawing steps for each picture.

use look::{Grade, Place, SIZE};
use std::sync::Arc;
use windows::{core::*, Win32::{Foundation::*, Graphics::{Direct3D::{Fxc::*, *}, Direct3D11::*, Dxgi::Common::*}}};

const SHADER: &str = r#"
Texture2D<float> ly : register(t0); Texture2D<float2> luv : register(t1); Texture3D<float4> lut : register(t2); SamplerState s : register(s0);
cbuffer C : register(b0) { float2 px; float sharp; float full; float2 seen; float n; float pad; float4 mx; float4 my; };
struct V { float4 p : SV_Position; float2 t : T; };
V vs(uint i : SV_VertexID) { V o; o.t = float2((i << 1) & 2, i & 2); o.p = float4(o.t * float2(2, -2) + float2(-1, 1), 0, 1); return o; }
float2 from(float2 t) { float3 p = float3(t / seen, 1); return float2(dot(mx.xyz, p), dot(my.xyz, p)) * seen; }
float level(float v) { return full > .5 ? v : (v * 255 - 16) / 219; }
float at(float2 t) { return level(ly.SampleLevel(s, min(t, seen - px * .5), 0)); }
float3 grade(float2 t, bool sharpen) {
  float y = at(t);
  if (sharpen && sharp > 0) y += (y - (at(t + float2(px.x, 0)) + at(t - float2(px.x, 0)) + at(t + float2(0, px.y)) + at(t - float2(0, px.y))) / 4) * sharp * 1.6;
  float2 c = (luv.SampleLevel(s, min(t, seen - px), 0) * 255 - 128) / (full > .5 ? 255 : 224);
  float3 rgb = saturate(float3(y + 1.5748 * c.y, y - .1873 * c.x - .4681 * c.y, y + 1.8556 * c.x));
  return lut.SampleLevel(s, rgb * (n - 1) / n + .5 / n, 0).rgb;
}
static const float3 K = float3(.2126, .7152, .0722);
float py(V i) : SV_Target { return (16 + 219 * dot(grade(from(i.t), true), K)) / 255; }
float2 puv(V i) : SV_Target { float3 c = grade(from(i.t), false); float y = dot(c, K); return (128 + 224 * float2((c.b - y) / 1.8556, (c.r - y) / 1.5748)) / 255; }
"#;

unsafe fn compile(entry: PCSTR, kind: PCSTR) -> Result<Vec<u8>> {
    let mut code = None;
    D3DCompile(SHADER.as_ptr() as _, SHADER.len(), None, None, None, entry, kind, D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &mut code, None)?;
    let b: ID3DBlob = code.ok_or(E_FAIL)?;
    Ok(std::slice::from_raw_parts(b.GetBufferPointer() as *const u8, b.GetBufferSize()).to_vec())
}

struct Plane { target: ID3D11Texture2D, view: ID3D11RenderTargetView, copy: ID3D11Texture2D, w: u32, h: u32 }
struct Sized { source: ID3D11Texture2D, views: [Option<ID3D11ShaderResourceView>; 2], planes: [Plane; 2], w: u32, h: u32 }
pub struct Painter {
    device: ID3D11Device, context: ID3D11DeviceContext,
    vs: ID3D11VertexShader, ps: [ID3D11PixelShader; 2], sampler: ID3D11SamplerState, numbers: ID3D11Buffer,
    sized: Option<Sized>, table: Option<(Arc<Grade>, ID3D11ShaderResourceView)>,
}
impl Painter {
    pub fn new(device: &ID3D11Device, context: &ID3D11DeviceContext) -> Result<Self> {
        unsafe {
            let (mut vs, mut y, mut uv, mut sampler, mut numbers) = (None, None, None, None, None);
            device.CreateVertexShader(&compile(s!("vs"), s!("vs_5_0"))?, None, Some(&mut vs))?;
            device.CreatePixelShader(&compile(s!("py"), s!("ps_5_0"))?, None, Some(&mut y))?;
            device.CreatePixelShader(&compile(s!("puv"), s!("ps_5_0"))?, None, Some(&mut uv))?;
            let edge = D3D11_TEXTURE_ADDRESS_CLAMP;
            device.CreateSamplerState(&D3D11_SAMPLER_DESC { Filter: D3D11_FILTER_MIN_MAG_MIP_LINEAR, AddressU: edge, AddressV: edge, AddressW: edge, ComparisonFunc: D3D11_COMPARISON_NEVER, MaxLOD: f32::MAX, ..Default::default() }, Some(&mut sampler))?;
            device.CreateBuffer(&D3D11_BUFFER_DESC { ByteWidth: 64, Usage: D3D11_USAGE_DEFAULT, BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32, ..Default::default() }, None, Some(&mut numbers))?;
            Ok(Self { device: device.clone(), context: context.clone(), vs: vs.ok_or(E_FAIL)?, ps: [y.ok_or(E_FAIL)?, uv.ok_or(E_FAIL)?], sampler: sampler.ok_or(E_FAIL)?, numbers: numbers.ok_or(E_FAIL)?, sized: None, table: None })
        }
    }
    unsafe fn texture(&self, w: u32, h: u32, format: DXGI_FORMAT, bind: i32) -> Result<ID3D11Texture2D> {
        let mut t = None;
        let read = bind == 0;
        self.device.CreateTexture2D(&D3D11_TEXTURE2D_DESC {
            Width: w, Height: h, MipLevels: 1, ArraySize: 1, Format: format, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: if read { D3D11_USAGE_STAGING } else { D3D11_USAGE_DEFAULT }, BindFlags: bind as u32, CPUAccessFlags: if read { D3D11_CPU_ACCESS_READ.0 as u32 } else { 0 }, MiscFlags: 0,
        }, None, Some(&mut t))?;
        t.ok_or(E_FAIL.into())
    }
    unsafe fn size(&mut self, w: u32, h: u32) -> Result<()> {
        if self.sized.as_ref().is_some_and(|s| (s.w, s.h) == (w, h)) { return Ok(()); }
        self.sized = None;
        let source = self.texture(w, h, DXGI_FORMAT_NV12, D3D11_BIND_SHADER_RESOURCE.0)?;
        let mut views = [None, None];
        for (v, f) in views.iter_mut().zip([DXGI_FORMAT_R8_UNORM, DXGI_FORMAT_R8G8_UNORM]) {
            let d = D3D11_SHADER_RESOURCE_VIEW_DESC { Format: f, ViewDimension: D3D_SRV_DIMENSION_TEXTURE2D, Anonymous: D3D11_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D11_TEX2D_SRV { MostDetailedMip: 0, MipLevels: 1 } } };
            self.device.CreateShaderResourceView(&source, Some(&d), Some(v))?;
        }
        let plane = |w, h, f| -> Result<Plane> {
            let target = self.texture(w, h, f, D3D11_BIND_RENDER_TARGET.0)?;
            let mut view = None;
            self.device.CreateRenderTargetView(&target, None, Some(&mut view))?;
            Ok(Plane { target, view: view.ok_or(E_FAIL)?, copy: self.texture(w, h, f, 0)?, w, h })
        };
        let planes = [plane(w, h, DXGI_FORMAT_R8_UNORM)?, plane(w / 2, h / 2, DXGI_FORMAT_R8G8_UNORM)?];
        self.sized = Some(Sized { source, views, planes, w, h });
        Ok(())
    }
    unsafe fn load(&mut self, g: &Arc<Grade>) -> Result<()> {
        if self.table.as_ref().is_some_and(|t| Arc::ptr_eq(&t.0, g)) { return Ok(()); }
        let (n, data) = (g.table.n as u32, g.table.half_floats());
        let d = D3D11_TEXTURE3D_DESC { Width: n, Height: n, Depth: n, MipLevels: 1, Format: DXGI_FORMAT_R16G16B16A16_FLOAT, Usage: D3D11_USAGE_IMMUTABLE, BindFlags: D3D11_BIND_SHADER_RESOURCE.0 as u32, ..Default::default() };
        let (mut t, mut v) = (None, None);
        self.device.CreateTexture3D(&d, Some(&D3D11_SUBRESOURCE_DATA { pSysMem: data.as_ptr() as _, SysMemPitch: n * 8, SysMemSlicePitch: n * n * 8 }), Some(&mut t))?;
        self.device.CreateShaderResourceView(&t.ok_or(E_FAIL)?, None, Some(&mut v))?;
        self.table = Some((g.clone(), v.ok_or(E_FAIL)?));
        Ok(())
    }

    /// Draws the changed picture and returns the two textures to read it from. `seen` is the part meant to be shown.
    #[allow(clippy::too_many_arguments)]
    pub fn paint(&mut self, g: &Arc<Grade>, at: Place, t: &ID3D11Texture2D, index: u32, (w, h): (u32, u32), seen: (usize, usize), full: bool) -> Result<[ID3D11Texture2D; 2]> {
        unsafe {
            self.size(w, h)?;
            self.load(g)?;
            let (c, s) = (&self.context, self.sized.as_ref().ok_or(E_FAIL)?);
            c.CopySubresourceRegion(&s.source, 0, 0, 0, 0, t, index, None);
            let numbers = [1. / w as f32, 1. / h as f32, g.sharp, full as u8 as f32, seen.0 as f32 / w as f32, seen.1 as f32 / h as f32, SIZE.max(g.table.n) as f32, 0., at[0], at[1], at[2], 0., at[3], at[4], at[5], 0.];
            c.UpdateSubresource(&self.numbers, 0, None, numbers.as_ptr() as _, 0, 0);
            c.IASetInputLayout(None);
            c.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            c.VSSetShader(&self.vs, None);
            c.PSSetConstantBuffers(0, Some(&[Some(self.numbers.clone())]));
            c.PSSetSamplers(0, Some(&[Some(self.sampler.clone())]));
            c.PSSetShaderResources(0, Some(&[s.views[0].clone(), s.views[1].clone(), self.table.as_ref().map(|t| t.1.clone())]));
            for (p, ps) in s.planes.iter().zip(&self.ps) {
                c.OMSetRenderTargets(Some(&[Some(p.view.clone())]), None);
                c.RSSetViewports(Some(&[D3D11_VIEWPORT { TopLeftX: 0., TopLeftY: 0., Width: p.w as f32, Height: p.h as f32, MinDepth: 0., MaxDepth: 1. }]));
                c.PSSetShader(ps, None);
                c.Draw(3, 0);
                c.CopyResource(&p.copy, &p.target);
            }
            c.OMSetRenderTargets(None, None);
            c.PSSetShaderResources(0, Some(&[None, None, None]));
            Ok([s.planes[0].copy.clone(), s.planes[1].copy.clone()])
        }
    }
}
