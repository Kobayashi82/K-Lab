"""Cambia la ruta de Python guardada en los lanzadores de uv (recurso RCDATA UV_PYTHON_PATH), para un venv que se ha
movido de carpeta sin reinstalar sus paquetes. Uso: python uv_ruta.py VIEJO NUEVO exe...  (solo Windows)"""
import ctypes, sys
from ctypes import wintypes as w
k = ctypes.WinDLL('kernel32', use_last_error=True)
k.LoadLibraryExW.restype = w.HMODULE; k.LoadLibraryExW.argtypes = [w.LPCWSTR, w.HANDLE, w.DWORD]
k.FindResourceW.restype = w.HANDLE; k.FindResourceW.argtypes = [w.HMODULE, w.LPCWSTR, w.LPCWSTR]
k.SizeofResource.restype = w.DWORD; k.SizeofResource.argtypes = [w.HMODULE, w.HANDLE]
k.LoadResource.restype = w.HANDLE; k.LoadResource.argtypes = [w.HMODULE, w.HANDLE]
k.LockResource.restype = ctypes.c_void_p; k.LockResource.argtypes = [w.HANDLE]
k.FreeLibrary.argtypes = [w.HMODULE]
k.BeginUpdateResourceW.restype = w.HANDLE; k.BeginUpdateResourceW.argtypes = [w.LPCWSTR, w.BOOL]
k.UpdateResourceW.argtypes = [w.HANDLE, w.LPCWSTR, w.LPCWSTR, w.WORD, ctypes.c_void_p, w.DWORD]
k.EndUpdateResourceW.argtypes = [w.HANDLE, w.BOOL]
RT_RCDATA = ctypes.cast(10, w.LPCWSTR)
NOMBRE = 'UV_PYTHON_PATH'
LANGS = [0x0409, 0x0000, 0x0400, 0x0800]

def leer(exe):
    h = k.LoadLibraryExW(exe, None, 0x2 | 0x20)  # LOAD_LIBRARY_AS_DATAFILE | AS_IMAGE_RESOURCE
    if not h: raise OSError(ctypes.get_last_error())
    try:
        r = k.FindResourceW(h, NOMBRE, RT_RCDATA)
        if not r: return None
        n = k.SizeofResource(h, r); p = k.LockResource(k.LoadResource(h, r))
        return ctypes.string_at(p, n)
    finally:
        k.FreeLibrary(h)

viejo, nuevo, *exes = sys.argv[1:]
for exe in exes:
    dato = leer(exe)
    if dato is None:
        print('sin recurso:', exe); continue
    ruta = dato.decode('utf-8')
    if not ruta.lower().startswith(viejo.lower()):
        print('no cambia:', exe, ruta); continue
    nueva = (nuevo + ruta[len(viejo):]).encode('utf-8')
    ok = False
    for lang in LANGS:
        u = k.BeginUpdateResourceW(exe, False)
        buf = ctypes.create_string_buffer(nueva, len(nueva))
        if k.UpdateResourceW(u, RT_RCDATA, NOMBRE, lang, buf, len(nueva)) and k.EndUpdateResourceW(u, False):
            if leer(exe) == nueva: ok = True; break
        else:
            k.EndUpdateResourceW(u, True)
    print('cambiado' if ok else 'FALLO', exe, '->', leer(exe).decode('utf-8'))
