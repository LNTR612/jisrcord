/*
 * Loaded into Discord Phoenix with LD_PRELOAD. It does three things.
 *
 * 1. Makes the microphone record and send in stereo. It finds the places in the voice
 *    engine by their code, never by address, and changes them in memory only. If any of
 *    them is missing or found more than once, nothing is changed and Discord runs as it
 *    always did.
 * 2. Keeps Jisr's proxy and certificate inside Phoenix. Without this, a web browser that
 *    Phoenix opens would inherit them, and lose its connection when Discord closes.
 *
 * 3. Puts another language into the interface: see language.c.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */
#define _GNU_SOURCE
#include <alloca.h>
#include <dlfcn.h>
#include <link.h>
#include <spawn.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <unistd.h>

#pragma GCC diagnostic ignored "-Wformat-extra-args"

#define ENGINE "libdiscord_media_core.so"

struct text { const uint8_t *at; size_t len; };

const char *jisr_language(const char *file); /* language.c */

static int find_text(struct dl_phdr_info *info, size_t size, void *out)
{
    (void)size;
    if (!info->dlpi_name || !strstr(info->dlpi_name, ENGINE)) return 0;
    struct text *text = out;
    for (int i = 0; i < info->dlpi_phnum; i++) {
        const ElfW(Phdr) *p = &info->dlpi_phdr[i];
        if (p->p_type == PT_LOAD && (p->p_flags & PF_X) && p->p_memsz > text->len) {
            text->at = (const uint8_t *)info->dlpi_addr + p->p_vaddr;
            text->len = p->p_memsz;
        }
    }
    return 1;
}

/* "41 3A ?? ..." into bytes and a mask */
static size_t parse(const char *s, uint8_t *bytes, uint8_t *mask)
{
    size_t n = 0;
    for (; *s; s += s[2] ? 3 : 2, n++) {
        mask[n] = s[0] != '?';
        bytes[n] = mask[n] ? (uint8_t)strtoul((char[]){s[0], s[1], 0}, 0, 16) : 0;
    }
    return n;
}

/* Returns how many times the pattern is there, and the first `max` places */
static int find(struct text text, const char *pattern, uint8_t **found, int max)
{
    uint8_t bytes[128], mask[128];
    size_t n = parse(pattern, bytes, mask), fixed = 0;
    while (fixed < n && mask[fixed]) fixed++;
    int count = 0;
    const uint8_t *at = text.at, *end = text.at + text.len - n;
    while (at < end && (at = memmem(at, end - at, bytes, fixed))) {
        size_t i = fixed;
        while (i < n && (!mask[i] || at[i] == bytes[i])) i++;
        if (i == n) {
            if (count < max) found[count] = (uint8_t *)at;
            count++;
        }
        at++;
    }
    return count;
}

static int protect(void *at, size_t len, int how)
{
    uintptr_t page = (uintptr_t)sysconf(_SC_PAGESIZE), from = (uintptr_t)at & ~(page - 1);
    return mprotect((void *)from, ((uintptr_t)at + len - from + page - 1) & ~(page - 1), how);
}

static uint8_t *put_jump(uint8_t *at, const void *to)
{
    static const uint8_t jump[] = {0xff, 0x25, 0, 0, 0, 0}; /* jmp [rip], address follows */
    memcpy(at, jump, sizeof jump);
    memcpy(at + sizeof jump, &to, sizeof to);
    return at + 14;
}

/* Runs `extra` before the function, then the `moved` bytes it replaced, then the rest of it.
   `moved` has to end between two instructions and hold nothing relative to its own address. */
static uint8_t *build(uint8_t *room, uint8_t *function, size_t moved, const uint8_t *extra, size_t extra_len)
{
    memcpy(room, extra, extra_len);
    memcpy(room + extra_len, function, moved);
    return put_jump(room + extra_len + moved, function + moved);
}

static int bitrate; /* bits per second, or 0 to leave it to Discord */

/* Every bitrate Discord asks its encoders for becomes ours, at a constant rate. Without it the
   microphone is stereo all the same, so this comes after and says so by itself */
static const char *constant(struct text text)
{
    uint8_t *set[1], *vbr[1];
    /* OPUS_SET_BITRATE (out, encoder, auto or most or this, bitrate). What it does with the number starts at +25 */
    if (find(text, "53 48 89 FB 85 D2 74 0C 83 FA 01 75 0C B9 FF FF FF FF EB 05 B9 18 FC FF FF 48 8B 7E 28 BE A2 0F 00 00 89 CA 31 C0 FF 15", set, 1) != 1)
        return "its bitrate was not found";
    /* OPUS_SET_VBR (out, encoder, on) */
    if (find(text, "53 48 89 FB 48 8B 7E 28 BE A6 0F 00 00 31 C0 FF 15", vbr, 1) != 1)
        return "its variable bitrate was not found";
    int32_t far;
    memcpy(&far, set[0] + 40, 4);
    const void *control = *(void **)(set[0] + 44 + far); /* opus_encoder_ctl */
    uint8_t *room = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (!control || room == MAP_FAILED) return "the system refused new code";
    static const uint8_t before[] = {0x53, 0x48, 0x89, 0xfb,             /* push rbx; mov rbx, rdi: as it began */
                                     0x56, 0x48, 0x83, 0xec, 0x08,       /* push rsi; sub rsp, 8 */
                                     0x48, 0x8b, 0x7e, 0x28,             /* mov rdi, [rsi+0x28] */
                                     0xbe, 0xa6, 0x0f, 0, 0,             /* mov esi, OPUS_SET_VBR */
                                     0x31, 0xd2, 0x31, 0xc0, 0x49, 0xbb}; /* xor edx, edx; xor eax, eax; mov r11, ... */
    static const uint8_t after[] = {0x41, 0xff, 0xd3, 0x48, 0x83, 0xc4, 0x08, 0x5e, 0xb9}; /* call r11; add rsp, 8; pop rsi; mov ecx, ... */
    static const uint8_t off[] = {0x31, 0xd2}; /* xor edx, edx */
    uint8_t *at = room;
    at = (uint8_t *)memcpy(at, before, sizeof before) + sizeof before;
    at = (uint8_t *)memcpy(at, &control, 8) + 8;
    at = (uint8_t *)memcpy(at, after, sizeof after) + sizeof after;
    at = (uint8_t *)memcpy(at, &bitrate, 4) + 4;
    at = put_jump(at, set[0] + 25);
    uint8_t *second = at + (15 & -(uintptr_t)at);
    build(second, vbr[0], 15, off, sizeof off);
    if (mprotect(room, 4096, PROT_READ | PROT_EXEC)) return "the system refused new code";
    if (protect(set[0], 16, PROT_READ | PROT_WRITE | PROT_EXEC) || protect(vbr[0], 16, PROT_READ | PROT_WRITE | PROT_EXEC)) return "the system refused a change";
    put_jump(set[0], room);
    put_jump(vbr[0], second);
    protect(set[0], 16, PROT_READ | PROT_EXEC);
    protect(vbr[0], 16, PROT_READ | PROT_EXEC);
    return 0;
}

static const char *patch(struct text text)
{
    uint8_t *formats[2], *config[1], *create[1], *fec[1];
    /* the two microphone formats on offer: 48000 Hz with one channel, 48000 Hz with two */
    if (find(text, "C7 84 24 ?? ?? 00 00 80 BB 00 00 66 C7 84 24 ?? ?? 00 00 01 00 C7 84 24 ?? ?? 00 00 80 BB 00 00 66 C7 84 24 ?? ?? 00 00 02 00", formats, 2) != 2)
        return "the microphone formats were not found";
    /* apply the send settings (this, settings, ...) */
    if (find(text, "55 41 57 41 56 41 55 41 54 53 48 81 EC ?? ?? 00 00 44 89 44 24 ?? 48 89 8C 24 ?? ?? 00 00 48 89 94 24 ?? ?? 00 00 49 89 F6 49 89 FC 4C 8B 6E 28 48 8D 46 38", config, 1) != 1)
        return "the send settings were not found";
    /* create an Opus encoder (out, rate, channels - 1, application) */
    if (find(text, "55 41 56 53 48 83 EC 10 41 89 D6 89 F5 48 89 FB C7 44 24 0C 00 00 00 00 40 0F B6 C5 48 8D 15 ?? ?? ?? ?? 0F B7 3C 42 41 8D 76 01 0F B6 C1 48 8D 0D", create, 1) != 1)
        return "the encoder was not found";
    /* OPUS_SET_INBAND_FEC (out, encoder, on) */
    if (find(text, "53 48 89 FB 0F B6 D2 48 8B 7E 28 BE AC 0F 00 00 31 C0 FF 15", fec, 1) != 1)
        return "the error correction was not found";
    /* The `stereo` flag the settings hook sets: the engine compares it at +0x58 */
    uint8_t *flag[1];
    if (find(text, "41 3A 46 58 75 ?? 41 0F B6 84 24 ?? ?? ?? ?? 41 3A 46 1A 75", flag, 1) != 1)
        return "the stereo setting was not found";
    if (flag[0] < config[0] || flag[0] > config[0] + 0x2000) return "the stereo setting is somewhere else now";

    /* Settings of the voice processing, made in two places. +0x6f is whether it keeps the
       channels apart. Without it, gain control and the low cut mix both into one */
    uint8_t *apart[2];
    if (find(text, "0F 93 43 70 0F 93 43 6E C6 43 6F 00", apart, 1) != 1 || find(text, "C6 43 68 02 C6 43 6F 00 66 C7 43 71 00 00", apart + 1, 1) != 1)
        return "the voice processing was not found";
    /* The pipe that plays your own voice back to you (out, kind, channels, ms). Made for one
       channel, it plays two at half the speed: a deep, slow voice */
    uint8_t *own[1];
    if (find(text, "BE 01 00 00 00 BA 01 00 00 00 B9 C8 00 00 00 FF 15", own, 1) != 1)
        return "the voice monitor was not found";
    struct { uint8_t *at; uint8_t value; } bytes[] = {{formats[0] + 19, 2}, {formats[1] + 19, 2}, {apart[0] + 11, 1}, {apart[1] + 7, 1}, {own[0] + 6, 2}};
    enum { BYTES = sizeof bytes / sizeof *bytes };

    uint8_t *room = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    if (room == MAP_FAILED) return "no memory";

    static const uint8_t set_stereo[] = {0xc6, 0x46, 0x58, 0x01};       /* mov byte [rsi+0x58], 1 */
    static const uint8_t as_audio[] = {0x80, 0xfa, 0x01, 0x75, 0x05,    /* cmp dl, 1; jne +5 */
                                       0xb9, 0x01, 0, 0, 0};            /* mov ecx, 1: Audio, not VoIP, which folds stereo */
    static const uint8_t no_fec[] = {0x80, 0x7e, 0x32, 0x01, 0x75, 0x02, /* cmp byte [rsi+0x32], 1; jne +2 */
                                     0x31, 0xd2};                       /* xor edx, edx: it forces a mono-ish mode */
    struct { uint8_t *at; size_t moved; const uint8_t *extra; size_t len; } hooks[] = {
        {config[0], 17, set_stereo, sizeof set_stereo},
        {create[0], 16, as_audio, sizeof as_audio},
        {fec[0], 16, no_fec, sizeof no_fec},
    };
    uint8_t *entry[3], *next = room;
    for (int i = 0; i < 3; i++) {
        entry[i] = next;
        next = build(next, hooks[i].at, hooks[i].moved, hooks[i].extra, hooks[i].len);
        next += 15 & -(uintptr_t)next;
    }
    if (mprotect(room, 4096, PROT_READ | PROT_EXEC)) return "the system refused new code";

    /* Everything is opened before anything is written, so it is all or nothing */
    for (int i = 0; i < 3; i++)
        if (protect(hooks[i].at, 16, PROT_READ | PROT_WRITE | PROT_EXEC)) return "the system refused a change";
    for (int i = 0; i < BYTES; i++)
        if (protect(bytes[i].at, 1, PROT_READ | PROT_WRITE | PROT_EXEC)) return "the system refused a change";
    for (int i = 0; i < 3; i++) put_jump(hooks[i].at, entry[i]);
    for (int i = 0; i < BYTES; i++) *bytes[i].at = bytes[i].value;
    for (int i = 0; i < 3; i++) protect(hooks[i].at, 16, PROT_READ | PROT_EXEC);
    for (int i = 0; i < BYTES; i++) protect(bytes[i].at, 1, PROT_READ | PROT_EXEC);
    return 0;
}

/* ---- programs Phoenix starts ---- */

static char root[4096]; /* Phoenix's folder, ending in '/', or empty in any other process */

static int ours(const char *program)
{
    return !root[0] || !program || !strncmp(program, root, strlen(root)) || !strncmp(program, "/proc/self/", 11);
}

/* What a program outside Phoenix gets for one of Phoenix's variables: itself, the value from
   before Jisr, or nothing */
static char *handed_on(char *entry)
{
    static const char *const names[] = {"HTTPS_PROXY=", "https_proxy=", "SSL_CERT_FILE=", "LD_PRELOAD=", "XDG_CURRENT_DESKTOP="};
    if (!strncmp(entry, "JISR_KEEP_", 10)) return entry + 10;
    if (!strncmp(entry, "JISR_", 5)) return 0;
    for (size_t i = 0; i < sizeof names / sizeof *names; i++)
        if (!strncmp(entry, names[i], strlen(names[i]))) return 0;
    return entry;
}

/* On the stack, because after a fork nothing may be allocated */
#define CLEAN(program, env)                                                   \
    if (!ours(program) && env) {                                              \
        size_t n = 0, kept = 0;                                               \
        while (env[n]) n++;                                                   \
        char **clean = alloca((n + 1) * sizeof *clean);                       \
        for (size_t i = 0; i < n; i++)                                        \
            if ((clean[kept] = handed_on(env[i]))) kept++;                    \
        clean[kept] = 0;                                                      \
        env = clean;                                                          \
    }

typedef int (*spawn_fn)(pid_t *, const char *, const posix_spawn_file_actions_t *, const posix_spawnattr_t *, char *const *, char *const *);
typedef int (*exec_fn)(const char *, char *const *, char *const *);
static spawn_fn real_spawn, real_spawnp;
static exec_fn real_execve, real_execvpe;

static void find_real(void)
{
    if (real_execvpe) return;
    real_spawn = (spawn_fn)dlsym(RTLD_NEXT, "posix_spawn");
    real_spawnp = (spawn_fn)dlsym(RTLD_NEXT, "posix_spawnp");
    real_execve = (exec_fn)dlsym(RTLD_NEXT, "execve");
    real_execvpe = (exec_fn)dlsym(RTLD_NEXT, "execvpe");
}

int posix_spawn(pid_t *pid, const char *path, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *attr, char *const argv[], char *const env[])
{
    find_real();
    CLEAN(path, env)
    return real_spawn(pid, path, actions, attr, argv, env);
}

int posix_spawnp(pid_t *pid, const char *file, const posix_spawn_file_actions_t *actions, const posix_spawnattr_t *attr, char *const argv[], char *const env[])
{
    find_real();
    CLEAN(file, env)
    return real_spawnp(pid, file, actions, attr, argv, env);
}

int execve(const char *path, char *const argv[], char *const env[])
{
    find_real();
    CLEAN(path, env)
    return real_execve(path, argv, env);
}

int execvpe(const char *file, char *const argv[], char *const env[])
{
    find_real();
    CLEAN(file, env)
    return real_execvpe(file, argv, env);
}

int execvp(const char *file, char *const argv[]) { return execvpe(file, argv, environ); }
int execv(const char *path, char *const argv[]) { return execve(path, argv, environ); }

/* ---- start ---- */

/* Before Phoenix's own code, so the engine starts with two channels and no thread is inside it yet */
__attribute__((constructor)) static void start(void)
{
    char path[4096];
    ssize_t n = readlink("/proc/self/exe", path, sizeof path - 128);
    if (n <= 0) return;
    path[n] = 0;
    char *name = strrchr(path, '/');
    if (!name || strcmp(name, "/discord-phoenix")) return;
    *name = 0;
    char *bin = strrchr(path, '/');
    if (!bin) return;
    find_real();
    bin[1] = 0;
    strcpy(root, path);
    const char *language = getenv("JISR_LANGUAGE");
    if (language && *language) {
        const char *problem = jisr_language(language);
        if (problem) fprintf(stderr, "jisr language: off, %s\n", problem);
    }
    const char *stereo = getenv("JISR_STEREO");
    if (!stereo || *stereo != '1') return;
    strcpy(bin, "/lib/discord-phoenix/" ENGINE);

    const char *problem = "the voice engine was not found";
    struct text text = {0, 0};
    if (dlopen(path, RTLD_NOW | RTLD_LOCAL)) {
        dl_iterate_phdr(find_text, &text);
        if (text.len) problem = patch(text);
    }
    const char *how = getenv("JISR_STEREO_HOW"), *said = getenv("JISR_STEREO_SAID");
    bitrate = how ? atoi(how) : 0;
    if (bitrate < 64000 || bitrate > 510000) bitrate = 0;
    const char *loose = !problem && bitrate ? constant(text) : 0;
    char line[160];
    if (problem) snprintf(line, sizeof line, "off, %s", problem);
    else if (loose) snprintf(line, sizeof line, "on, but Discord chooses the bitrate: %s", loose);
    else if (bitrate) snprintf(line, sizeof line, "on, %d kbps", bitrate / 1000);
    else strcpy(line, "on");
    fprintf(stderr, "jisr stereo: %s\n", line);
    FILE *out = said && *said ? fopen(said, "w") : 0;
    if (out) {
        fputs(line, out);
        fclose(out);
    }
}
