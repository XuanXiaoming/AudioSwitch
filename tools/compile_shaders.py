"""Compile GPUI's D3D11 HLSL shaders without the Windows SDK.

Uses the d3dcompiler_47.dll that ships with every Windows system to produce the
same .cso files that gpui_renderer_d3d11's build script would generate with
fxc.exe. Usage:
    python tools/compile_shaders.py <path-to-gpui_renderer_d3d11>/src/shaders.hlsl shaders/precompiled
"""
import ctypes, sys, os

modules = ["quad", "opaque_quad", "shadow", "path_tile", "underline", "monochrome_sprite", "subpixel_sprite", "polychrome_sprite"]
stages = [("vertex", "vs"), ("fragment", "ps")]

class D3D_SHADER_MACRO(ctypes.Structure):
    _fields_ = [("Name", ctypes.c_char_p), ("Definition", ctypes.c_char_p)]

def main():
    src_path, out_dir = sys.argv[1], sys.argv[2]
    os.makedirs(out_dir, exist_ok=True)
    src = open(src_path, "rb").read()
    dll = ctypes.WinDLL("d3dcompiler_47.dll")
    D3DCompile = dll.D3DCompile
    D3DCompile.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_char_p, ctypes.c_void_p, ctypes.c_void_p,
                           ctypes.c_char_p, ctypes.c_char_p, ctypes.c_uint, ctypes.c_uint,
                           ctypes.POINTER(ctypes.c_void_p), ctypes.POINTER(ctypes.c_void_p)]
    D3DCompile.restype = ctypes.c_long
    D3DCOMPILE_OPTIMIZATION_LEVEL3 = 1 << 15
    ok = 0
    for module in modules:
        for suffix, profile in stages:
            entry = f"{module}_{suffix}".encode()
            target = f"{profile}_4_1".encode()
            code = ctypes.c_void_p()
            errors = ctypes.c_void_p()
            hr = D3DCompile(src, len(src), src_path.encode(), None, None, entry, target,
                            D3DCOMPILE_OPTIMIZATION_LEVEL3, 0, ctypes.byref(code), ctypes.byref(errors))
            if hr != 0 or not code.value:
                msg = b""
                if errors.value:
                    vtbl = ctypes.cast(errors, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
                    get_buffer = ctypes.WINFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p)(vtbl[3])
                    ptr = get_buffer(errors)
                    msg = ctypes.string_at(ptr) if ptr else b"unknown error"
                raise SystemExit(f"compile failed for {entry.decode()} ({target.decode()}): hr=0x{hr & 0xffffffff:08x} {msg.decode(errors='replace')}")
            vtbl = ctypes.cast(code, ctypes.POINTER(ctypes.POINTER(ctypes.c_void_p))).contents
            get_buffer = ctypes.WINFUNCTYPE(ctypes.c_void_p, ctypes.c_void_p)(vtbl[3])
            get_size = ctypes.WINFUNCTYPE(ctypes.c_size_t, ctypes.c_void_p)(vtbl[4])
            ptr = get_buffer(code)
            size = get_size(code)
            data = ctypes.string_at(ptr, size)
            open(os.path.join(out_dir, f"{module}_{profile}.cso"), "wb").write(data)
            ok += 1
    print(f"compiled {ok} shaders into {out_dir}")

if __name__ == "__main__":
    main()
