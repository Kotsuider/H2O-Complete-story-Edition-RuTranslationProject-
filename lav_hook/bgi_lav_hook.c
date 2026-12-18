#define COBJMACROS
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <ole2.h>
#include <dshow.h>
#include <stdio.h>
#include <stdarg.h>
#include <string.h>

/* Official LAV Filters CLSIDs */
static const GUID CLSID_LAVSplitterSource =
    {0xB98D13E7, 0x55DB, 0x4385, {0xA3, 0x3D, 0x09, 0xFD, 0x1B, 0xA2, 0x63, 0x38}};
static const GUID CLSID_LAVVideoDecoder =
    {0xEE30215D, 0x164F, 0x4A92, {0xA4, 0xEB, 0x9D, 0x4C, 0x13, 0x39, 0x0F, 0x9F}};
static const GUID CLSID_LAVAudioDecoder =
    {0xE8E73B6B, 0x4CB3, 0x44A4, {0xBE, 0x99, 0x4F, 0x7B, 0xCB, 0x96, 0xE4, 0x91}};

typedef HRESULT (WINAPI *PFN_CoCreateInstance)(
    REFCLSID rclsid, LPUNKNOWN pUnkOuter, DWORD dwClsContext, REFIID riid, LPVOID *ppv);
typedef HRESULT (STDMETHODCALLTYPE *PFN_RenderFile)(
    IGraphBuilder *This, LPCWSTR lpcwstrFile, LPCWSTR lpcwstrPlayList);
typedef HRESULT (STDAPICALLTYPE *PFN_DllGetClassObject)(
    REFCLSID rclsid, REFIID riid, LPVOID *ppv);

static PFN_CoCreateInstance g_RealCoCreateInstance = NULL;
static PFN_RenderFile g_RealRenderFile = NULL;
static BOOL g_RenderFileHooked = FALSE;

static HMODULE g_hLavSplitter = NULL;
static HMODULE g_hLavVideo = NULL;
static HMODULE g_hLavAudio = NULL;
static WCHAR g_GameDir[MAX_PATH] = {0};
static WCHAR g_LavDir[MAX_PATH] = {0};
static WCHAR g_LogPath[MAX_PATH] = {0};

#define ENABLE_LOG 0

static void log_msg(const char *fmt, ...) {
#if ENABLE_LOG
    if (!g_LogPath[0]) return;
    FILE *f = _wfopen(g_LogPath, L"a");
    if (!f) return;
    va_list ap;
    va_start(ap, fmt);
    vfprintf(f, fmt, ap);
    fprintf(f, "\n");
    va_end(ap);
    fclose(f);
#else
    (void)fmt;
#endif
}

static void init_paths(void) {
    DWORD length = GetModuleFileNameW(NULL, g_GameDir, MAX_PATH);
    if (!length || length >= MAX_PATH) {
        g_GameDir[0] = L'\0';
        return;
    }
    WCHAR *slash = wcsrchr(g_GameDir, L'\\');
    if (!slash) {
        g_GameDir[0] = L'\0';
        return;
    }
    *(slash + 1) = L'\0';
    _snwprintf(g_LavDir, MAX_PATH - 1, L"%lslav\\", g_GameDir);
    _snwprintf(g_LogPath, MAX_PATH - 1, L"%lsbgi_lav_hook.log", g_GameDir);
}

static LPCWSTR resolve_movie(LPCWSTR file, WCHAR patched[MAX_PATH]) {
    if (!file || !g_GameDir[0]) return file;
    WCHAR full[MAX_PATH];
    DWORD length = GetFullPathNameW(file, MAX_PATH, full, NULL);
    if (!length || length >= MAX_PATH) return file;

    /* Only the loose opening movies in the game's root use these ARC names. */
    size_t root = wcslen(g_GameDir);
    if (_wcsnicmp(full, g_GameDir, root) != 0) return file;
    const WCHAR *name = full + root;
    if (wcslen(name) != 13 || _wcsnicmp(name, L"data00", 6) != 0
        || _wcsicmp(name + 9, L".arc") != 0
        || name[8] != L'0'
        || !((name[6] >= L'5' && name[6] <= L'8' && (name[7] == L'0' || name[7] == L'5'))
             || (name[6] == L'9' && name[7] == L'0'))) return file;

    if (_snwprintf(patched, MAX_PATH, L"%lspatch\\%ls", g_GameDir, name) < 0) return file;
    DWORD attributes = GetFileAttributesW(patched);
    if (attributes == INVALID_FILE_ATTRIBUTES || (attributes & FILE_ATTRIBUTE_DIRECTORY)) return file;
    return patched;
}

static HMODULE load_lav_ax(const WCHAR *filename) {
    WCHAR full[MAX_PATH] = {0};
    _snwprintf(full, MAX_PATH - 1, L"%s%s", g_LavDir, filename);
    HMODULE h = LoadLibraryExW(full, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
    if (!h) {
        log_msg("[ERR] LoadLibraryExW failed for %ls (err=%lu)", full, GetLastError());
    }
    return h;
}

static HRESULT create_filter_from_module(HMODULE hMod, const GUID *clsid, IBaseFilter **ppFilter) {
    *ppFilter = NULL;
    if (!hMod) return E_HANDLE;
    PFN_DllGetClassObject pGetClass = (PFN_DllGetClassObject)GetProcAddress(hMod, "DllGetClassObject");
    if (!pGetClass) {
        log_msg("[ERR] DllGetClassObject not found");
        return E_FAIL;
    }
    IClassFactory *pCF = NULL;
    HRESULT hr = pGetClass(clsid, &IID_IClassFactory, (void **)&pCF);
    if (FAILED(hr) || !pCF) {
        log_msg("[ERR] DllGetClassObject failed hr=0x%08lX", hr);
        return FAILED(hr) ? hr : E_FAIL;
    }
    hr = IClassFactory_CreateInstance(pCF, NULL, &IID_IBaseFilter, (void **)ppFilter);
    IClassFactory_Release(pCF);
    if (FAILED(hr)) {
        log_msg("[ERR] CreateInstance(IBaseFilter) failed hr=0x%08lX", hr);
    }
    return hr;
}

static BOOL ensure_lav_loaded(void) {
    if (!g_hLavSplitter) g_hLavSplitter = load_lav_ax(L"LAVSplitter.ax");
    if (!g_hLavVideo)    g_hLavVideo    = load_lav_ax(L"LAVVideo.ax");
    if (!g_hLavAudio)    g_hLavAudio    = load_lav_ax(L"LAVAudio.ax");
    return (g_hLavSplitter != NULL && g_hLavVideo != NULL && g_hLavAudio != NULL);
}

static HRESULT STDMETHODCALLTYPE Hooked_RenderFile(
    IGraphBuilder *This, LPCWSTR lpcwstrFile, LPCWSTR lpcwstrPlayList)
{
    WCHAR patched[MAX_PATH];
    LPCWSTR source = resolve_movie(lpcwstrFile, patched);
    log_msg("[RenderFile] file=%ls", source ? source : L"(null)");

    if (lpcwstrFile && ensure_lav_loaded()) {
        IBaseFilter *pSplitter = NULL;
        IBaseFilter *pVideo = NULL;
        IBaseFilter *pAudio = NULL;
        IFileSourceFilter *pFileSrc = NULL;
        IEnumPins *pEnum = NULL;
        HRESULT hr;
        int rendered = 0;

        hr = create_filter_from_module(g_hLavSplitter, &CLSID_LAVSplitterSource, &pSplitter);
        if (SUCCEEDED(hr)) hr = create_filter_from_module(g_hLavVideo, &CLSID_LAVVideoDecoder, &pVideo);
        if (SUCCEEDED(hr)) hr = create_filter_from_module(g_hLavAudio, &CLSID_LAVAudioDecoder, &pAudio);

        if (SUCCEEDED(hr)) {
            IGraphBuilder_AddFilter(This, pSplitter, L"LAV Splitter Source");
            IGraphBuilder_AddFilter(This, pVideo, L"LAV Video Decoder");
            IGraphBuilder_AddFilter(This, pAudio, L"LAV Audio Decoder");

            hr = IBaseFilter_QueryInterface(pSplitter, &IID_IFileSourceFilter, (void **)&pFileSrc);
            if (SUCCEEDED(hr) && pFileSrc) {
                hr = IFileSourceFilter_Load(pFileSrc, source, NULL);
                log_msg("  LAVSplitter Load hr=0x%08lX", hr);
                IFileSourceFilter_Release(pFileSrc);
            }

            if (SUCCEEDED(hr)) {
                hr = IBaseFilter_EnumPins(pSplitter, &pEnum);
                if (SUCCEEDED(hr) && pEnum) {
                    IPin *pPin = NULL;
                    while (IEnumPins_Next(pEnum, 1, &pPin, NULL) == S_OK) {
                        PIN_DIRECTION dir;
                        if (SUCCEEDED(IPin_QueryDirection(pPin, &dir)) && dir == PINDIR_OUTPUT) {
                            HRESULT hrR = IGraphBuilder_Render(This, pPin);
                            log_msg("  Render output pin hr=0x%08lX", hrR);
                            if (SUCCEEDED(hrR)) rendered++;
                        }
                        IPin_Release(pPin);
                    }
                    IEnumPins_Release(pEnum);
                }
            }
        }

        if (pSplitter) IBaseFilter_Release(pSplitter);
        if (pVideo)    IBaseFilter_Release(pVideo);
        if (pAudio)    IBaseFilter_Release(pAudio);

        if (rendered > 0) {
            log_msg("  [OK] Rendered %d pin(s) via portable LAV Filters", rendered);
            return S_OK;
        }
        log_msg("  [WARN] Portable LAV failed (rendered=%d), falling back to default RenderFile", rendered);
    }

    return g_RealRenderFile(This, source, lpcwstrPlayList);
}

static void hook_graph_vtable(IGraphBuilder *pGraph) {
    if (g_RenderFileHooked || !pGraph) return;
    void **vtable = *(void ***)pGraph;
    DWORD oldProt = 0;
    /* IGraphBuilder::RenderFile is vtable slot 13 (offset 0x34) */
    if (VirtualProtect(&vtable[13], sizeof(void *), PAGE_READWRITE, &oldProt)) {
        g_RealRenderFile = (PFN_RenderFile)vtable[13];
        vtable[13] = (void *)Hooked_RenderFile;
        VirtualProtect(&vtable[13], sizeof(void *), oldProt, &oldProt);
        g_RenderFileHooked = TRUE;
        log_msg("[OK] Hooked IGraphBuilder::RenderFile (vtable[13]=%p)", (void *)g_RealRenderFile);
    }
}

static HRESULT WINAPI Hooked_CoCreateInstance(
    REFCLSID rclsid, LPUNKNOWN pUnkOuter, DWORD dwClsContext, REFIID riid, LPVOID *ppv)
{
    HRESULT hr = g_RealCoCreateInstance(rclsid, pUnkOuter, dwClsContext, riid, ppv);
    if (SUCCEEDED(hr) && ppv && *ppv &&
        IsEqualGUID(rclsid, &CLSID_FilterGraph) &&
        IsEqualGUID(riid, &IID_IGraphBuilder))
    {
        hook_graph_vtable((IGraphBuilder *)(*ppv));
    }
    return hr;
}

static BOOL hook_iat_co_create_instance(void) {
    HMODULE hExe = GetModuleHandleW(NULL);
    if (!hExe) return FALSE;

    BYTE *base = (BYTE *)hExe;
    IMAGE_DOS_HEADER *dos = (IMAGE_DOS_HEADER *)base;
    if (dos->e_magic != IMAGE_DOS_SIGNATURE) return FALSE;
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + dos->e_lfanew);
    if (nt->Signature != IMAGE_NT_SIGNATURE) return FALSE;

    IMAGE_DATA_DIRECTORY impDir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!impDir.VirtualAddress) return FALSE;

    IMAGE_IMPORT_DESCRIPTOR *imp = (IMAGE_IMPORT_DESCRIPTOR *)(base + impDir.VirtualAddress);
    for (; imp->Name; imp++) {
        const char *dllName = (const char *)(base + imp->Name);
        if (_stricmp(dllName, "ole32.dll") != 0) continue;

        IMAGE_THUNK_DATA *orig = (IMAGE_THUNK_DATA *)(base + (imp->OriginalFirstThunk ? imp->OriginalFirstThunk : imp->FirstThunk));
        IMAGE_THUNK_DATA *first = (IMAGE_THUNK_DATA *)(base + imp->FirstThunk);

        for (; orig->u1.AddressOfData; orig++, first++) {
            if (IMAGE_SNAP_BY_ORDINAL(orig->u1.Ordinal)) continue;
            IMAGE_IMPORT_BY_NAME *ibn = (IMAGE_IMPORT_BY_NAME *)(base + orig->u1.AddressOfData);
            if (strcmp((const char *)ibn->Name, "CoCreateInstance") == 0) {
                DWORD oldProt = 0;
                if (VirtualProtect(&first->u1.Function, sizeof(void *), PAGE_READWRITE, &oldProt)) {
                    g_RealCoCreateInstance = (PFN_CoCreateInstance)(void *)first->u1.Function;
                    first->u1.Function = (DWORD)(void *)Hooked_CoCreateInstance;
                    VirtualProtect(&first->u1.Function, sizeof(void *), oldProt, &oldProt);
                    log_msg("[OK] Hooked BGI.exe IAT ole32!CoCreateInstance (%p)", (void *)g_RealCoCreateInstance);
                    return TRUE;
                }
            }
        }
    }
    log_msg("[ERR] ole32!CoCreateInstance not found in BGI.exe IAT");
    return FALSE;
}

BOOL WINAPI DllMain(HINSTANCE hinstDLL, DWORD fdwReason, LPVOID lpvReserved) {
    (void)lpvReserved;
    if (fdwReason == DLL_PROCESS_ATTACH) {
        DisableThreadLibraryCalls(hinstDLL);
        init_paths();
#if ENABLE_LOG
        FILE *f = _wfopen(g_LogPath, L"w");
        if (f) fclose(f);
#endif
        log_msg("[INIT] bgi_lav_hook.dll attached. LAV dir=%ls", g_LavDir);
        hook_iat_co_create_instance();
    }
    return TRUE;
}
