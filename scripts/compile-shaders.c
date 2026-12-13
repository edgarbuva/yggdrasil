#define COBJMACROS
#include <d3dcompiler.h>
#include <stdio.h>

// Match the entry points and Shader Model used by gpui_renderer_d3d11.
static HRESULT compile(const char *module, const char *stage, const char *profile) {
    char entry[64];
    wchar_t output[64];
    snprintf(entry, sizeof entry, "%s_%s", module, stage);
    swprintf(output, 64, L"%hs_%.2hs.cso", module, profile);
    ID3DBlob *code = NULL, *errors = NULL;
    HRESULT hr = D3DCompileFromFile(L"shaders.hlsl", NULL, NULL, entry, profile,
                                   D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, &code, &errors);
    if (errors) {
        fwrite(ID3D10Blob_GetBufferPointer(errors), 1, ID3D10Blob_GetBufferSize(errors), stderr);
        ID3D10Blob_Release(errors);
    }
    if (SUCCEEDED(hr)) {
        hr = D3DWriteBlobToFile(code, output, TRUE);
        ID3D10Blob_Release(code);
    }
    if (FAILED(hr)) fprintf(stderr, "%s: HRESULT 0x%lx\n", entry, hr);
    return hr;
}

int main(void) {
    const char *modules[] = {"quad", "opaque_quad", "shadow", "path_tile", "underline",
                             "monochrome_sprite", "subpixel_sprite", "polychrome_sprite"};
    for (size_t i = 0; i < sizeof modules / sizeof modules[0]; ++i) {
        if (FAILED(compile(modules[i], "vertex", "vs_4_1")) ||
            FAILED(compile(modules[i], "fragment", "ps_4_1"))) return 1;
    }
    return 0;
}
