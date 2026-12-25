#include <d3d11.h>
#include <dxgi1_2.h>
#include <wrl/client.h>
#include <memory>
#include <new>
#include <stdlib.h>
#include "imgui.h"
#include "imgui/imgui_impl_dx11.h"

using Microsoft::WRL::ComPtr;

// Process-local diagnostic policy for synthetic renderers. Assertions still
// terminate the process. A failure must never prompt on the shared desktop.
extern "C" int f1t_fixture_errors_to_stderr() {
    SetErrorMode(GetErrorMode() | SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX |
                 SEM_NOOPENFILEERRORBOX);
    _set_abort_behavior(0, _CALL_REPORTFAULT);
    return _set_error_mode(_OUT_TO_STDERR) == -1 ? 0 : 1;
}

struct Dx11 {
    ComPtr<ID3D11Device> device;
    ComPtr<ID3D11DeviceContext> context;
    ComPtr<IDXGISwapChain1> swap_chain;
    ComPtr<ID3D11RenderTargetView> target;
    UINT target_height = 0;
    bool imgui_ready = false;

    ~Dx11() {
        if (imgui_ready)
            ImGui_ImplDX11_Shutdown();
    }

    HRESULT create_target() {
        ComPtr<ID3D11Texture2D> buffer;
        const auto result = swap_chain->GetBuffer(0, IID_PPV_ARGS(&buffer));
        if (FAILED(result))
            return result;
        D3D11_TEXTURE2D_DESC desc{};
        buffer->GetDesc(&desc);
        target_height = desc.Height;
        return device->CreateRenderTargetView(buffer.Get(), nullptr, &target);
    }
};

extern "C" HRESULT f1t_dx11_create(HWND window, Dx11** out) {
    auto dx = std::unique_ptr<Dx11>(new (std::nothrow) Dx11);
    if (!dx)
        return E_OUTOFMEMORY;

    auto result = D3D11CreateDevice(nullptr, D3D_DRIVER_TYPE_HARDWARE, nullptr, 0,
        nullptr, 0, D3D11_SDK_VERSION, &dx->device, nullptr, &dx->context);
    if (FAILED(result))
        return result;

    ComPtr<IDXGIDevice> dxgi_device;
    ComPtr<IDXGIAdapter> adapter;
    ComPtr<IDXGIFactory2> factory;
    if (FAILED(result = dx->device.As(&dxgi_device)) ||
        FAILED(result = dxgi_device->GetAdapter(&adapter)) ||
        FAILED(result = adapter->GetParent(IID_PPV_ARGS(&factory))))
        return result;

    DXGI_SWAP_CHAIN_DESC1 desc{};
    desc.Format = DXGI_FORMAT_R8G8B8A8_UNORM;
    desc.SampleDesc.Count = 1;
    desc.BufferUsage = DXGI_USAGE_RENDER_TARGET_OUTPUT;
    desc.BufferCount = 2;
    desc.SwapEffect = DXGI_SWAP_EFFECT_FLIP_DISCARD;
    result = factory->CreateSwapChainForHwnd(dx->device.Get(), window, &desc, nullptr, nullptr, &dx->swap_chain);
    if (FAILED(result))
        return result;
    factory->MakeWindowAssociation(window, DXGI_MWA_NO_ALT_ENTER);
    result = dx->create_target();
    if (SUCCEEDED(result))
        *out = dx.release();
    return result;
}

extern "C" HRESULT f1t_dx11_upload(Dx11* dx) {
    dx->imgui_ready = ImGui_ImplDX11_Init(dx->device.Get(), dx->context.Get());
    if (!dx->imgui_ready || !ImGui_ImplDX11_CreateDeviceObjects())
        return E_FAIL;
    return S_OK;
}

extern "C" void f1t_dx11_destroy(Dx11* dx) {
    delete dx;
}

extern "C" HRESULT f1t_dx11_resize(Dx11* dx, UINT width, UINT height) {
    dx->context->OMSetRenderTargets(0, nullptr, nullptr);
    dx->target.Reset();
    const auto result = dx->swap_chain->ResizeBuffers(0, width, height, DXGI_FORMAT_UNKNOWN, 0);
    return FAILED(result) ? result : dx->create_target();
}

extern "C" void f1t_dx11_draw(Dx11* dx) {
    auto* target = dx->target.Get();
    dx->context->OMSetRenderTargets(1, &target, nullptr);
    const float background[]{0.f, 0.f, 0.f, 1.f};
    dx->context->ClearRenderTargetView(target, background);
    ImGui_ImplDX11_RenderDrawData(ImGui::GetDrawData(), dx->target_height);
}

extern "C" HRESULT f1t_dx11_present(Dx11* dx) {
    return dx->swap_chain->Present(1, 0);
}

extern "C" HRESULT f1t_dx11_read_rgb(Dx11* dx, unsigned char* output, UINT width, UINT height) {
    ComPtr<ID3D11Texture2D> buffer;
    auto result = dx->swap_chain->GetBuffer(0, IID_PPV_ARGS(&buffer));
    if (FAILED(result))
        return result;
    D3D11_TEXTURE2D_DESC desc{};
    buffer->GetDesc(&desc);
    if (width != desc.Width || height != desc.Height)
        return E_INVALIDARG;
    desc.Usage = D3D11_USAGE_STAGING;
    desc.BindFlags = 0;
    desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ;
    desc.MiscFlags = 0;
    ComPtr<ID3D11Texture2D> staging;
    result = dx->device->CreateTexture2D(&desc, nullptr, &staging);
    if (FAILED(result))
        return result;
    dx->context->CopyResource(staging.Get(), buffer.Get());
    D3D11_MAPPED_SUBRESOURCE mapped{};
    result = dx->context->Map(staging.Get(), 0, D3D11_MAP_READ, 0, &mapped);
    if (FAILED(result))
        return result;
    for (UINT y = 0; y < height; ++y) {
        const auto* row = static_cast<const unsigned char*>(mapped.pData) + y * mapped.RowPitch;
        for (UINT x = 0; x < width; ++x) {
            *output++ = row[x * 4];
            *output++ = row[x * 4 + 1];
            *output++ = row[x * 4 + 2];
        }
    }
    dx->context->Unmap(staging.Get(), 0);
    return S_OK;
}
