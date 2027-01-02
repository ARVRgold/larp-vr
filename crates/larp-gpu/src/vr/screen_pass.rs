//! What every pass over a whole picture needs: a root signature with constants and one table of
//! textures, a pipeline without depth, and views.
use std::mem::ManuallyDrop;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

/// `words` constants at b0, `views` textures from t0 and a linear sampler at s0, and in a table of its
/// own one texture at u0 to write into.
pub(super) fn root(device: &ID3D12Device, words: u32, views: u32) -> windows::core::Result<ID3D12RootSignature> {
    let ranges = [(D3D12_DESCRIPTOR_RANGE_TYPE_SRV, views), (D3D12_DESCRIPTOR_RANGE_TYPE_UAV, 1)]
        .map(|(kind, count)| D3D12_DESCRIPTOR_RANGE { RangeType: kind, NumDescriptors: count, ..Default::default() });
    let table = |range| D3D12_ROOT_PARAMETER {
        ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
        Anonymous: D3D12_ROOT_PARAMETER_0 { DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE { NumDescriptorRanges: 1, pDescriptorRanges: range } },
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
    };
    let params = [crate::host::root_param_constants(0, words), table(&ranges[0]), table(&ranges[1])];
    let sampler = D3D12_STATIC_SAMPLER_DESC {
        Filter: D3D12_FILTER_MIN_MAG_MIP_LINEAR,
        AddressU: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressV: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        AddressW: D3D12_TEXTURE_ADDRESS_MODE_CLAMP,
        MaxLOD: f32::MAX,
        ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        ..Default::default()
    };
    let desc = D3D12_ROOT_SIGNATURE_DESC {
        NumParameters: params.len() as u32,
        pParameters: params.as_ptr(),
        NumStaticSamplers: 1,
        pStaticSamplers: &sampler,
        Flags: D3D12_ROOT_SIGNATURE_FLAG_NONE,
    };
    // SAFETY: the description and what it points to live through the calls.
    unsafe {
        let mut blob = None;
        D3D12SerializeRootSignature(&desc, D3D_ROOT_SIGNATURE_VERSION_1, &mut blob, None)?;
        let blob = blob.ok_or(windows::Win32::Foundation::E_FAIL)?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        device.CreateRootSignature(0, bytes)
    }
}

/// Draws a triangle over everything into targets of these formats.
pub(super) fn pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    code: [&[u8]; 2],
    formats: &[DXGI_FORMAT],
) -> windows::core::Result<ID3D12PipelineState> {
    let [vs, ps] = code.map(|c| D3D12_SHADER_BYTECODE { pShaderBytecode: c.as_ptr().cast(), BytecodeLength: c.len() });
    let mut pso = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root.clone())),
        VS: vs,
        PS: ps,
        SampleMask: u32::MAX,
        RasterizerState: D3D12_RASTERIZER_DESC { FillMode: D3D12_FILL_MODE_SOLID, CullMode: D3D12_CULL_MODE_NONE, ..Default::default() },
        PrimitiveTopologyType: D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
        NumRenderTargets: formats.len() as u32,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        ..Default::default()
    };
    for (i, format) in formats.iter().enumerate() {
        pso.RTVFormats[i] = *format;
        pso.BlendState.RenderTarget[i].RenderTargetWriteMask = D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8;
    }
    // SAFETY: code and description live through the call.
    let made = unsafe { device.CreateGraphicsPipelineState(&pso) };
    drop(ManuallyDrop::into_inner(pso.pRootSignature));
    made
}

/// A program that writes into the texture at u0.
pub(super) fn program(device: &ID3D12Device, root: &ID3D12RootSignature, code: &[u8]) -> windows::core::Result<ID3D12PipelineState> {
    let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
        pRootSignature: ManuallyDrop::new(Some(root.clone())),
        CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
        ..Default::default()
    };
    // SAFETY: code and description live through the call.
    let made = unsafe { device.CreateComputePipelineState(&desc) };
    drop(ManuallyDrop::into_inner(desc.pRootSignature));
    made
}

pub(super) fn heap(device: &ID3D12Device, kind: D3D12_DESCRIPTOR_HEAP_TYPE, count: u32) -> windows::core::Result<ID3D12DescriptorHeap> {
    let flags = if kind == D3D12_DESCRIPTOR_HEAP_TYPE_RTV { D3D12_DESCRIPTOR_HEAP_FLAG_NONE } else { D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE };
    // SAFETY: a plain description.
    unsafe { device.CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC { Type: kind, NumDescriptors: count, Flags: flags, NodeMask: 0 }) }
}

pub(super) fn view(format: DXGI_FORMAT, plane: u32) -> D3D12_SHADER_RESOURCE_VIEW_DESC {
    D3D12_SHADER_RESOURCE_VIEW_DESC {
        Format: format,
        ViewDimension: D3D12_SRV_DIMENSION_TEXTURE2D,
        Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
        Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 { Texture2D: D3D12_TEX2D_SRV { MipLevels: 1, PlaneSlice: plane, ..Default::default() } },
    }
}

pub(super) fn whole([w, h]: [u32; 2]) -> RECT {
    RECT { left: 0, top: 0, right: w as i32, bottom: h as i32 }
}

/// Draws over `part` of targets of a size.
pub(super) fn fill(list: &ID3D12GraphicsCommandList, targets: &[D3D12_CPU_DESCRIPTOR_HANDLE], [w, h]: [u32; 2], part: RECT) {
    // SAFETY: an open list, the handles are live.
    unsafe {
        list.OMSetRenderTargets(targets.len() as u32, Some(targets.as_ptr()), false, None);
        list.RSSetViewports(&[D3D12_VIEWPORT { TopLeftX: 0.0, TopLeftY: 0.0, Width: w as f32, Height: h as f32, MinDepth: 0.0, MaxDepth: 1.0 }]);
        list.RSSetScissorRects(&[part]);
        list.IASetPrimitiveTopology(D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
        list.DrawInstanced(3, 1, 0, 0);
    }
}
