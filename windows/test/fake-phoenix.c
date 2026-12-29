/* fake-phoenix.mjs for Windows, where Phoenix has to be a real program. It also asks Windows for
   the proxy and starts another program, the way Phoenix does, so the tests see what jisr.dll does. */
#define UNICODE
#include <windows.h>
#include <winhttp.h>
#include <wincrypt.h>
#include <stdio.h>
#include <wchar.h>

static FILE *out;
static void text(const WCHAR *s)
{
    if (!s) { fputs("null", out); return; }
    char utf8[8192];
    WideCharToMultiByte(CP_UTF8, 0, s, -1, utf8, sizeof utf8, 0, 0);
    fputc('"', out);
    for (char *c = utf8; *c; c++) { if (*c == '"' || *c == '\\') fputc('\\', out); fputc(*c, out); }
    fputc('"', out);
}

int wmain(int n, WCHAR **args)
{
    WCHAR to[1024], fresh[1100], line[1200], value[4096];
    if (!GetEnvironmentVariableW(L"JISR_TEST_ENV", to, 1024)) return 2;
    swprintf(line, 1200, L"cmd /d /c set > \"%ls.child\"", to);
    STARTUPINFOW startup = {.cb = sizeof startup};
    PROCESS_INFORMATION child;
    if (CreateProcessW(0, line, 0, 0, 0, CREATE_NO_WINDOW, 0, 0, &startup, &child)) WaitForSingleObject(child.hProcess, 10000);
    WINHTTP_CURRENT_USER_IE_PROXY_CONFIG config = {0};
    WinHttpGetIEProxyConfigForCurrentUser(&config);

    swprintf(fresh, 1100, L"%ls.tmp", to);
    out = _wfopen(fresh, L"wb");
    fputs("{\"systemProxy\":", out);
    text(config.lpszProxy);
    static const WCHAR *const names[] = {L"JISR_PROXY", L"JISR_CA", L"JISR_LOAD", L"JISR_UI", L"JISR_LANGUAGE", L"JISR_LOOKS", L"JISR_THEMES", L"JISR_THEMES_ON", L"JISR_STEREO_HOW", L"JISR_STEREO_SAID"};
    for (int i = 0; i < (int)(sizeof names / sizeof *names); i++) {
        fprintf(out, ",\"%ls\":", names[i]);
        text(GetEnvironmentVariableW(names[i], value, 4096) ? value : 0);
    }
    fputs(",\"args\":[", out);
    for (int i = 1; i < n; i++) { if (i > 1) fputc(',', out); text(args[i]); }
    fprintf(out, "],\"pid\":%lu}", GetCurrentProcessId());
    fclose(out);
    /* Refused while the test reads the one before */
    for (int i = 0; i < 200 && !MoveFileExW(fresh, to, MOVEFILE_REPLACE_EXISTING); i++) Sleep(5);
    if (GetEnvironmentVariableW(L"JISR_TEST_CRASH", value, 4096) && (GetEnvironmentVariableW(L"JISR_UI", value, 4096) || GetEnvironmentVariableW(L"JISR_LOOKS", value, 4096))) TerminateProcess(GetCurrentProcess(), 0xC0000005);
    if (GetEnvironmentVariableW(L"JISR_TEST_FAULT", value, 4096)) *(volatile int *)8 = 1;
    /* Never called: it only makes this program import what jisr.dll changes */
    if (n > 100) CertGetCertificateChain(0, 0, 0, 0, 0, 0, 0, 0);
    Sleep(INFINITE);
}
