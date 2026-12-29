/*
 * jisr.dll, loaded into Discord Phoenix on Windows before Phoenix's own code runs. The Windows
 * counterpart of phoenix.c.
 *
 * On Windows, Phoenix takes its proxy and its trusted certificates from the system and ignores
 * the environment. This answers those two questions inside this one process, so the system's
 * settings and certificate store are never touched:
 *
 * 1. Phoenix's system proxy is Jisr's gateway.
 * 2. A certificate signed by this run's authority is checked by Windows against that authority
 *    alone. Every other certificate is checked as it always was.
 * 3. Phoenix comes back with Jisr when it restarts itself, and any other program it opens is
 *    told nothing about Jisr.
 * 4. The microphone records and sends in stereo, with the options of Phoenix Stereo's plugin for
 *    Sunbird (github.com/9at00/phoenix-stereo). stereo/engine.c finds the places in the voice
 *    engine by their code, and they change in memory only. If one of them is missing, nothing is
 *    changed and Discord runs as it always did.
 * 5. The interface in another language: language.c swaps the texts before Phoenix reads them.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#define WIN32_LEAN_AND_MEAN
#define UNICODE
#define _UNICODE
#include <windows.h>
#include <wincrypt.h>
#include <winhttp.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <wchar.h>
#include "language.h"
#include "stereo/engine.h"

static WCHAR proxy[64], authority[MAX_PATH * 4], load[MAX_PATH * 12], self[MAX_PATH * 4];

/* What became of the stereo microphone, for Jisr to show */
static void tell(const char *text)
{
    WCHAR path[MAX_PATH * 4];
    DWORD len = GetEnvironmentVariableW(L"JISR_STEREO_SAID", path, ARRAYSIZE(path)), wrote;
    if (!len || len >= ARRAYSIZE(path)) return;
    HANDLE file = CreateFileW(path, GENERIC_WRITE, FILE_SHARE_READ, 0, CREATE_ALWAYS, 0, 0);
    if (file == INVALID_HANDLE_VALUE) return;
    WriteFile(file, text, (DWORD)strlen(text), &wrote, 0);
    CloseHandle(file);
}

static void say(const char *text)
{
    DWORD wrote;
    HANDLE out = GetStdHandle(STD_ERROR_HANDLE);
    if (out && out != INVALID_HANDLE_VALUE) WriteFile(out, text, (DWORD)strlen(text), &wrote, 0);
}

/* ---- the proxy ---- */

static BOOL WINAPI system_proxy(WINHTTP_CURRENT_USER_IE_PROXY_CONFIG *config)
{
    /* The caller frees what it gets with GlobalFree */
    size_t size = (wcslen(proxy) + 1) * sizeof *proxy;
    WCHAR *copy = GlobalAlloc(GMEM_FIXED, size);
    if (!copy) return FALSE;
    memcpy(copy, proxy, size);
    memset(config, 0, sizeof *config);
    config->lpszProxy = copy;
    return TRUE;
}

/* ---- the certificate ---- */

typedef BOOL(WINAPI *chain_fn)(HCERTCHAINENGINE, PCCERT_CONTEXT, LPFILETIME, HCERTSTORE, PCERT_CHAIN_PARA, DWORD, LPVOID, PCCERT_CHAIN_CONTEXT *);
static chain_fn real_chain;
static PCCERT_CONTEXT root;
static HCERTCHAINENGINE only_root;

static BOOL CALLBACK open_authority(PINIT_ONCE once, void *unused, void **out)
{
    (void)once, (void)unused, (void)out;
    BYTE der[4096];
    DWORD size = 0;
    HANDLE file = CreateFileW(authority, GENERIC_READ, FILE_SHARE_READ, 0, OPEN_EXISTING, 0, 0);
    if (file == INVALID_HANDLE_VALUE) return TRUE;
    BOOL got = ReadFile(file, der, sizeof der, &size, 0);
    CloseHandle(file);
    if (!got) return TRUE;
    HCERTSTORE store = CertOpenStore(CERT_STORE_PROV_MEMORY, 0, 0, CERT_STORE_CREATE_NEW_FLAG, 0);
    PCCERT_CONTEXT added = 0;
    if (!store || !CertAddEncodedCertificateToStore(store, X509_ASN_ENCODING, der, size, CERT_STORE_ADD_ALWAYS, &added)) return TRUE;
    CERT_CHAIN_ENGINE_CONFIG config = {.cbSize = sizeof config, .hExclusiveRoot = store};
    if (CertCreateCertificateChainEngine(&config, &only_root)) root = added;
    return TRUE;
}

static BOOL WINAPI chain(HCERTCHAINENGINE engine, PCCERT_CONTEXT cert, LPFILETIME time, HCERTSTORE extra, PCERT_CHAIN_PARA para, DWORD flags, LPVOID reserved, PCCERT_CHAIN_CONTEXT *out)
{
    static INIT_ONCE once = INIT_ONCE_STATIC_INIT;
    InitOnceExecuteOnce(&once, open_authority, 0, 0);
    /* Only the name is compared here. Windows still checks the signature, the dates and the host */
    if (root && cert && CertCompareCertificateName(X509_ASN_ENCODING, &cert->pCertInfo->Issuer, &root->pCertInfo->Subject)) engine = only_root;
    return real_chain(engine, cert, time, extra, para, flags, reserved, out);
}

/* ---- programs Phoenix starts ---- */

typedef BOOL(WINAPI *create_fn)(LPCWSTR, LPWSTR, LPSECURITY_ATTRIBUTES, LPSECURITY_ATTRIBUTES, BOOL, DWORD, LPVOID, LPCWSTR, LPSTARTUPINFOW, LPPROCESS_INFORMATION);
static create_fn real_create;

/* Has the suspended process load each library in `list`, split by '|', before its own code */
static BOOL load_into(HANDLE process, HANDLE thread, const WCHAR *list)
{
    /* kernel32 sits at the same address in every process of a boot */
    PAPCFUNC function = (PAPCFUNC)(void *)GetProcAddress(GetModuleHandleW(L"kernel32.dll"), "LoadLibraryW");
    while (*list) {
        const WCHAR *end = wcschr(list, L'|');
        size_t len = end ? (size_t)(end - list) : wcslen(list);
        if (len) {
            /* Fresh memory is zero, which ends the text */
            void *there = VirtualAllocEx(process, 0, (len + 1) * sizeof *list, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
            if (!there || !WriteProcessMemory(process, there, list, len * sizeof *list, 0) || !QueueUserAPC(function, thread, (ULONG_PTR)there)) return FALSE;
        }
        list += len + (end != 0);
    }
    return TRUE;
}

static int is_self(const WCHAR *program, const WCHAR *line)
{
    if (program) return !_wcsicmp(program, self);
    if (!line) return 0;
    size_t len = wcslen(self);
    if (*line == L'"') return !_wcsnicmp(line + 1, self, len) && line[len + 1] == L'"';
    return !_wcsnicmp(line, self, len) && (!line[len] || line[len] == L' ');
}

/* The environment `from`, or this process's own, without anything of Jisr's */
static WCHAR *without_jisr(const void *from, DWORD flags)
{
    WCHAR *own = 0;
    /* Nothing here starts programs with an ANSI environment; leave one as it is */
    if (from && !(flags & CREATE_UNICODE_ENVIRONMENT)) return 0;
    const WCHAR *at = from ? from : (own = GetEnvironmentStringsW());
    if (!at) return 0;
    const WCHAR *end = at;
    while (*end) end += wcslen(end) + 1;
    WCHAR *clean = HeapAlloc(GetProcessHeap(), HEAP_ZERO_MEMORY, (end - at + 2) * sizeof *clean), *to = clean;
    for (; clean && *at; at += wcslen(at) + 1) {
        if (!_wcsnicmp(at, L"JISR_", 5)) continue;
        wcscpy(to, at);
        to += wcslen(at) + 1;
    }
    if (own) FreeEnvironmentStringsW(own);
    return clean;
}

/* A Phoenix that has no use for Jisr. One is what sends crash reports, which Phoenix starts next to itself.
   The other opens a profile for the pages, started without JISR_UI: it hands the link to this one and closes */
static int helper(const WCHAR *env, DWORD flags)
{
    static const WCHAR reporter[] = L"DISCORD_DESKTOP_CRASH_REPORTER=";
    if (!env || !(flags & CREATE_UNICODE_ENVIRONMENT)) return 0;
    int pages = 0;
    for (; *env; env += wcslen(env) + 1) {
        if (!_wcsnicmp(env, reporter, ARRAYSIZE(reporter) - 1)) return 1;
        pages |= !_wcsnicmp(env, L"JISR_UI=", 8);
    }
    return !pages && GetEnvironmentVariableW(L"JISR_UI", 0, 0);
}

static BOOL WINAPI create(LPCWSTR program, LPWSTR line, LPSECURITY_ATTRIBUTES pa, LPSECURITY_ATTRIBUTES ta, BOOL inherit, DWORD flags, LPVOID env, LPCWSTR dir, LPSTARTUPINFOW startup, LPPROCESS_INFORMATION info)
{
    if (!is_self(program, line) || helper(env, flags)) {
        WCHAR *clean = without_jisr(env, flags);
        BOOL ok = real_create(program, line, pa, ta, inherit, clean ? flags | CREATE_UNICODE_ENVIRONMENT : flags, clean ? clean : env, dir, startup, info);
        DWORD error = GetLastError();
        if (clean) HeapFree(GetProcessHeap(), 0, clean);
        SetLastError(error);
        return ok;
    }
    if (!real_create(program, line, pa, ta, inherit, flags | CREATE_SUSPENDED, env, dir, startup, info)) return FALSE;
    load_into(info->hProcess, info->hThread, load);
    if (!(flags & CREATE_SUSPENDED)) ResumeThread(info->hThread);
    return TRUE;
}

/* ---- stereo ---- */

typedef struct { USHORT bytes, room; WCHAR *text; } nt_string;
typedef struct { ULONG flags; const nt_string *path, *name; BYTE *base; ULONG size; } nt_loaded;
typedef LONG(NTAPI *watch_fn)(ULONG, void(CALLBACK *)(ULONG, const nt_loaded *, void *), void *, void **);

static BYTE *read_file(const WCHAR *path, DWORD *size)
{
    HANDLE file = CreateFileW(path, GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_DELETE, 0, OPEN_EXISTING, 0, 0);
    if (file == INVALID_HANDLE_VALUE) return 0;
    DWORD got = 0;
    *size = GetFileSize(file, 0);
    BYTE *data = *size == INVALID_FILE_SIZE ? 0 : VirtualAlloc(0, *size, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if (data && (!ReadFile(file, data, *size, &got, 0) || got != *size)) {
        VirtualFree(data, 0, MEM_RELEASE);
        data = 0;
    }
    CloseHandle(file);
    return data;
}

/* Writes what differs between the two files into the loaded engine, after checking all of it */
static const char *write_changes(BYTE *base, const BYTE *before, const BYTE *after)
{
    const IMAGE_NT_HEADERS *nt = (const IMAGE_NT_HEADERS *)(before + ((const IMAGE_DOS_HEADER *)before)->e_lfanew);
    for (int write = 0; write < 2; write++) {
        const IMAGE_SECTION_HEADER *part = IMAGE_FIRST_SECTION(nt);
        for (int i = 0; i < nt->FileHeader.NumberOfSections; i++, part++) {
            const BYTE *a = before + part->PointerToRawData, *b = after + part->PointerToRawData;
            BYTE *live = base + part->VirtualAddress;
            if (!memcmp(a, b, part->SizeOfRawData)) continue;
            DWORD old;
            if (write && !VirtualProtect(live, part->SizeOfRawData, PAGE_EXECUTE_READWRITE, &old)) return "Windows refused a change";
            for (DWORD k = 0; k < part->SizeOfRawData; k++) {
                if (a[k] == b[k]) continue;
                if (write) live[k] = b[k];
                else if (live[k] != a[k]) return "something else changed the voice engine first";
            }
            if (write) VirtualProtect(live, part->SizeOfRawData, old, &old);
        }
    }
    FlushInstructionCache(GetCurrentProcess(), 0, 0);
    return 0;
}

/* The same as Phoenix Stereo's plugin: a constant bitrate, and raw unless it is turned off */
static engine_options stereo_options(void)
{
    char how[32];
    int bitrate = DEFAULT_BITRATE, raw = 1;
    DWORD len = GetEnvironmentVariableA("JISR_STEREO_HOW", how, sizeof how);
    if (len && len < sizeof how) sscanf(how, "%d %d", &bitrate, &raw);
    if (bitrate < MIN_BITRATE || bitrate > MAX_BITRATE) bitrate = DEFAULT_BITRATE;
    engine_options options = {
        .bitrate = bitrate, .channels = 2, .complexity = DEFAULT_COMPLEXITY, .frame_ms = FRAME_MS_FIXED, .vbr_constraint = 1,
        .bandwidth = BW_FB_IDX, .max_bandwidth = BW_FB_IDX, .signal = SIG_MUSIC_IDX, .lsb_depth = LSB_DEPTH_MAX, .application = APP_VOIP_IDX,
    };
    engine_set_raw(&options, raw != 0);
    return options;
}

/* The engine is in memory here, and none of its code has run yet */
static void CALLBACK loaded(ULONG reason, const nt_loaded *it, void *unused)
{
    static const WCHAR engine[] = L"discord_media_core.dll";
    static LONG once;
    WCHAR path[MAX_PATH * 4];
    (void)unused;
    if (reason != 1 || it->name->bytes != sizeof engine - sizeof *engine || _wcsnicmp(it->name->text, engine, ARRAYSIZE(engine) - 1)) return;
    if (it->path->bytes >= sizeof path || InterlockedExchange(&once, 1)) return;
    memcpy(path, it->path->text, it->path->bytes);
    path[it->path->bytes / sizeof *path] = 0;

    engine_options options = stereo_options();
    char problem[200] = "the voice engine could not be read";
    DWORD size;
    BYTE *before = read_file(path, &size), *after = before ? read_file(path, &size) : 0;
    if (after) {
        engine_result result = engine_patch(after, size, options);
        const char *failed = result.code == ENGINE_OK ? write_changes(it->base, before, after) : 0;
        if (result.code == ENGINE_ALREADY) strcpy(problem, "the voice engine's file is already changed by Phoenix Stereo, which stays in charge");
        else if (result.code != ENGINE_OK) snprintf(problem, sizeof problem, "this version's voice engine is different (%s)", result.detail);
        else snprintf(problem, sizeof problem, "%s", failed ? failed : "");
    }
    if (before) VirtualFree(before, 0, MEM_RELEASE);
    if (after) VirtualFree(after, 0, MEM_RELEASE);
    char line[240];
    if (*problem) snprintf(line, sizeof line, "off, %s", problem);
    else snprintf(line, sizeof line, "on, %d kbps%s", options.bitrate / 1000, engine_is_raw(&options) ? ", raw" : "");
    tell(line);
    say("jisr stereo: ");
    say(line);
    say("\n");
}

/* ---- start ---- */

/* Points Phoenix's import of `name` at `to`. Other libraries in the process keep the real one */
static void *replace(const char *library, const char *name, void *to)
{
    BYTE *base = (BYTE *)GetModuleHandleW(0);
    IMAGE_NT_HEADERS *nt = (IMAGE_NT_HEADERS *)(base + ((IMAGE_DOS_HEADER *)base)->e_lfanew);
    IMAGE_DATA_DIRECTORY dir = nt->OptionalHeader.DataDirectory[IMAGE_DIRECTORY_ENTRY_IMPORT];
    if (!dir.VirtualAddress) return 0;
    for (IMAGE_IMPORT_DESCRIPTOR *from = (IMAGE_IMPORT_DESCRIPTOR *)(base + dir.VirtualAddress); from->Name; from++) {
        if (_stricmp((char *)base + from->Name, library) || !from->OriginalFirstThunk) continue;
        IMAGE_THUNK_DATA *names = (IMAGE_THUNK_DATA *)(base + from->OriginalFirstThunk), *slots = (IMAGE_THUNK_DATA *)(base + from->FirstThunk);
        for (; names->u1.AddressOfData; names++, slots++) {
            if (IMAGE_SNAP_BY_ORDINAL(names->u1.Ordinal)) continue;
            if (strcmp((char *)((IMAGE_IMPORT_BY_NAME *)(base + names->u1.AddressOfData))->Name, name)) continue;
            void *before = (void *)slots->u1.Function;
            DWORD old;
            if (!VirtualProtect(&slots->u1.Function, sizeof slots->u1.Function, PAGE_READWRITE, &old)) return 0;
            slots->u1.Function = (ULONG_PTR)to;
            VirtualProtect(&slots->u1.Function, sizeof slots->u1.Function, old, &old);
            return before;
        }
    }
    return 0;
}

static int setting(const WCHAR *name, WCHAR *to, DWORD room)
{
    DWORD len = GetEnvironmentVariableW(name, to, room);
    if (len && len < room) return 1;
    *to = 0;
    return 0;
}

/* ---- where Discord crashed ----
   Its own reporter sends the crash away and leaves nothing here. This writes down only addresses inside
   programs, never memory. It takes no lock of the loader's, as the thread that crashed may hold it. */
static HANDLE crash_file = INVALID_HANDLE_VALUE;
static volatile LONG crashes;

static int place(char *out, size_t room, void *address)
{
    MEMORY_BASIC_INFORMATION in;
    if (!VirtualQuery(address, &in, sizeof in) || in.Type != MEM_IMAGE) return snprintf(out, room, " ?");
    const BYTE *base = in.AllocationBase;
    const IMAGE_NT_HEADERS *head = (const void *)(base + ((const IMAGE_DOS_HEADER *)base)->e_lfanew);
    /* The size tells which file it is */
    return snprintf(out, room, " %lx+%llx", (unsigned long)head->OptionalHeader.SizeOfImage, (unsigned long long)((const BYTE *)address - base));
}

static LONG CALLBACK crashed(EXCEPTION_POINTERS *what)
{
    DWORD code = what->ExceptionRecord->ExceptionCode;
    if (code != EXCEPTION_ACCESS_VIOLATION && code != EXCEPTION_ILLEGAL_INSTRUCTION && code != EXCEPTION_PRIV_INSTRUCTION) return EXCEPTION_CONTINUE_SEARCH;
    /* Some are expected and handled by who made them. The last lines are the ones that count */
    if (InterlockedIncrement(&crashes) > 50) return EXCEPTION_CONTINUE_SEARCH;
    char line[1200];
    SYSTEMTIME now;
    GetSystemTime(&now);
    size_t at = (size_t)snprintf(line, sizeof line, "%04u-%02u-%02uT%02u:%02u:%02uZ %08lx at", now.wYear, now.wMonth, now.wDay, now.wHour, now.wMinute, now.wSecond, code);
    at += (size_t)place(line + at, sizeof line - at, what->ExceptionRecord->ExceptionAddress);
    at += (size_t)snprintf(line + at, sizeof line - at, " from");
    void *from[24];
    USHORT count = RtlCaptureStackBackTrace(0, ARRAYSIZE(from), from, 0);
    for (USHORT i = 0; i < count && at < sizeof line - 60; i++) at += (size_t)place(line + at, sizeof line - at, from[i]);
    line[at++] = '\n';
    DWORD wrote;
    WriteFile(crash_file, line, (DWORD)at, &wrote, 0);
    return EXCEPTION_CONTINUE_SEARCH;
}

static void watch_crashes(void)
{
    WCHAR path[MAX_PATH * 4];
    if (!setting(L"JISR_CRASH", path, ARRAYSIZE(path))) return;
    /* Kept from one start to the next, but never big */
    WIN32_FILE_ATTRIBUTE_DATA had;
    if (GetFileAttributesExW(path, GetFileExInfoStandard, &had) && had.nFileSizeLow > 200000) DeleteFileW(path);
    crash_file = CreateFileW(path, FILE_APPEND_DATA, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE, 0, OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, 0);
    if (crash_file != INVALID_HANDLE_VALUE) AddVectoredExceptionHandler(0, crashed);
}

BOOL WINAPI DllMain(HINSTANCE module, DWORD reason, LPVOID reserved)
{
    (void)reserved;
    if (reason != DLL_PROCESS_ATTACH) return TRUE;
    DisableThreadLibraryCalls(module);
    if (!setting(L"JISR_PROXY", proxy, ARRAYSIZE(proxy)) || !setting(L"JISR_CA", authority, ARRAYSIZE(authority))) return TRUE;
    setting(L"JISR_LOAD", load, ARRAYSIZE(load));
    GetModuleFileNameW(0, self, ARRAYSIZE(self));
    watch_crashes();
    /* The certificate goes first: a proxy whose certificates are refused would leave Discord offline */
    real_chain = (chain_fn)replace("crypt32.dll", "CertGetCertificateChain", (void *)chain);
    int on = real_chain && replace("winhttp.dll", "WinHttpGetIEProxyConfigForCurrentUser", (void *)system_proxy);
    real_create = (create_fn)replace("kernel32.dll", "CreateProcessW", (void *)create);
    /* Jisr looks for this mutex to know that its Phoenix is still open */
    WCHAR mark[40], mutex[64], stereo[4];
    if (setting(L"JISR_RUN", mark, ARRAYSIZE(mark))) {
        swprintf(mutex, ARRAYSIZE(mutex), L"Local\\Jisr-%ls", mark);
        CreateMutexW(0, FALSE, mutex);
    }
    watch_fn watch = (watch_fn)(void *)GetProcAddress(GetModuleHandleW(L"ntdll.dll"), "LdrRegisterDllNotification");
    void *cookie;
    if (watch && setting(L"JISR_STEREO", stereo, ARRAYSIZE(stereo)) && *stereo == L'1') watch(0, loaded, 0, &cookie);
    WCHAR words[MAX_PATH * 4];
    if (setting(L"JISR_LANGUAGE", words, ARRAYSIZE(words))) {
        size_t texts = 0;
        const char *problem = jisr_language(words, &texts);
        char line[120];
        if (problem) snprintf(line, sizeof line, "jisr language: off, %s\n", problem);
        else snprintf(line, sizeof line, "jisr language: %u texts\n", (unsigned)texts);
        say(line);
    }
    say(on ? "jisr gateway: on\n" : "jisr gateway: off, this Phoenix asks Windows for its proxy in another way\n");
    return TRUE;
}
